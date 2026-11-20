//! Language-independent read-only projections of a workspace application.
//!
//! The DTOs in this module contain owned identities and values. They never
//! expose a mutable `SaveFile`, `RecordIndex`, payload pointer, or infrastructure
//! handle. Localized names and formatted display text belong to adapters.

use std::path::PathBuf;

use super::editor_actions::{
    ActionCapability, CapabilityAccess, CapabilityReason, CollectionFingerprint, FlagEditorTarget,
    FlagValueState, InventoryContainer, InventoryLocation, InventoryTargetMetadata, MemberPath,
    PayloadPath, ReadCategory, ScopeId, SlotKey, SupportEditorTarget, TypedInventoryTarget,
    make_capability,
};
pub use crate::application::storage::workspace_reader::FileCapability;
use crate::application::workspace::{
    DocumentBinding, DocumentBuffer, DocumentGeneration, DocumentRevision, FieldId, FileId,
    FolderGeneration, OpaqueRecordId, PathKey, SessionId, WorkspaceActionError,
    WorkspaceApplication, WorkspaceId,
};
use fefw_core::domain::convoy::ConvoySlot;
use fefw_core::domain::convoy_topology::{
    ConvoyLayoutState, ConvoyTopology, EditAction, STACK_CAPACITY_131072, Stackability,
    StackabilityUnknownReason,
};
use fefw_core::domain::unit::{CarriedItem, UnitAggregate};

/// Session-wide identity captured with one read snapshot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkspaceBinding {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub session_revision: u64,
    pub baseline_manifest_hash: [u8; 32],
}

impl WorkspaceBinding {
    pub(crate) fn from_application(application: &WorkspaceApplication) -> Self {
        Self {
            workspace_id: application.workspace_id,
            session_id: application.session_id,
            folder_generation: application.folder_generation,
            session_revision: application.session_revision,
            baseline_manifest_hash: application.baseline_manifest_hash,
        }
    }

    /// Returns the workspace identity this binding was captured from.
    #[must_use]
    pub fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }

    /// Returns the session identity this binding was captured from.
    #[must_use]
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Returns the folder generation observed at capture time.
    #[must_use]
    pub fn folder_generation(&self) -> FolderGeneration {
        self.folder_generation
    }

    /// Returns the session revision observed at capture time.
    #[must_use]
    pub fn session_revision(&self) -> u64 {
        self.session_revision
    }
}

/// Owned, language-independent workspace snapshot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkspaceSnapshot {
    pub binding: WorkspaceBinding,
    pub root_path: PathBuf,
    pub files: Vec<FileSnapshot>,
    pub pending_changes: Vec<PendingChangeView>,
}

impl WorkspaceSnapshot {
    /// Finds one file snapshot by stable file identity.
    #[must_use]
    pub fn file(&self, file_id: FileId) -> Option<&FileSnapshot> {
        self.files.iter().find(|file| file.file_id == file_id)
    }
}

impl WorkspaceApplication {
    /// Produces an owned, language-independent snapshot of the whole workspace.
    #[must_use]
    pub fn snapshot(&self) -> WorkspaceSnapshot {
        project_workspace(self, self.topology.as_ref())
    }

    /// Returns one file's owned read model.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceActionError::MissingFile`] when the file is not part of
    /// this application.
    pub fn file_snapshot(
        &self,
        file_id: FileId,
    ) -> std::result::Result<FileSnapshot, WorkspaceActionError> {
        let document = self
            .document(file_id)
            .ok_or(WorkspaceActionError::MissingFile { file_id })?;
        Ok(project_file(self, document, self.topology.as_ref()))
    }
}

/// One file's metadata, values, and capability reasons.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileSnapshot {
    pub file_id: FileId,
    pub path_key: PathKey,
    pub display_path: String,
    pub byte_len: u64,
    pub content_sha256: [u8; 32],
    pub document_generation: DocumentGeneration,
    pub document_revision: DocumentRevision,
    pub read_capability: ActionCapability,
    pub write_capability: ActionCapability,
    pub records: Vec<UnitRecordView>,
    pub convoy: Option<ConvoyView>,
    pub economy: Option<EconomyView>,
    pub settings: Option<SettingsView>,
    pub supports: Option<SupportsView>,
    pub flags: Vec<FlagMapView>,
}

/// Unit record keyed by its stable document record identity.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnitRecordView {
    pub record_id: OpaqueRecordId,
    pub person_id: u32,
    pub active_class: u32,
    pub flags: u16,
    pub progress: [u8; 9],
    pub stats: UnitStatsView,
    pub level: u8,
    pub exp: u8,
    pub hp: u8,
    pub pending_hp: u8,
    pub hp_stock: u8,
    pub max_hp_stock: u8,
    pub masteries: Vec<MasteryView>,
    pub classes: Vec<ClassEntryView>,
    pub carried_items: Vec<CarriedItemView>,
    pub carried_add_target: Option<TypedInventoryTarget>,
    pub skill_lists: Vec<SkillListView>,
    pub write_capability: ActionCapability,
}

/// Nine gained unit statistics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnitStatsView {
    pub hp_gained: i16,
    pub strength: i16,
    pub magic: i16,
    pub dexterity: i16,
    pub speed: i16,
    pub luck: i16,
    pub defense: i16,
    pub resistance: i16,
    pub charm: i16,
}

/// Existing mastery entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MasteryView {
    pub discipline: u8,
    pub exp: u16,
}

/// Existing unlocked-class entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClassEntryView {
    pub class_id: u32,
    pub value: u8,
    pub flags: u8,
}

/// Existing carried item and its bound replacement target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CarriedItemView {
    pub entry_index: u32,
    pub item_id: u32,
    pub tag: u8,
    pub extra: [u8; 8],
    pub target: TypedInventoryTarget,
    pub write_capability: ActionCapability,
}

/// Raw skill list with no inferred arts/traits category.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SkillListView {
    pub list_index: u32,
    pub entries: Vec<SkillEntryView>,
    pub write_capability: ActionCapability,
}

/// One raw skill entry inside a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillEntryView {
    pub entry_index: u32,
    pub skill_id: u32,
}

/// Convoy scope and every observed physical slot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ConvoyView {
    pub scope: ScopeId,
    /// The validated topology, when a profile and rule set are available.
    pub topology: Option<ConvoyTopology>,
    /// Observed layout state. Unknown and anomalous states remain read-only.
    pub layout: ConvoyLayoutState,
    /// Number of physical slots observed in the document.
    pub observed_slot_count: Option<u16>,
    /// Expected count when the active profile has one, otherwise zero.
    pub expected_count: u16,
    /// Regular-instance range in the declared topology.
    pub regular_range: (u16, u16),
    /// Fixed-stack range in the declared topology.
    pub stack_range: (u16, u16),
    pub collection_revision: DocumentRevision,
    pub collection_fingerprint: CollectionFingerprint,
    pub slots: Vec<InventorySlotView>,
    /// Regular-region add destination. It is present only when the injected
    /// topology is initialized and its Add action is admitted.
    pub add_target: Option<TypedInventoryTarget>,
    /// Fixed-stack-region add destination. It is kept separate from the regular
    /// destination because the two regions have different physical identities.
    pub fixed_stack_add_target: Option<TypedInventoryTarget>,
    pub add_reason: Option<CapabilityReason>,
    pub write_capability: ActionCapability,
}

/// One convoy slot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InventorySlotView {
    pub slot: SlotKey,
    pub container: InventoryContainer,
    pub quantity: u16,
    pub item: Option<ItemView>,
    pub stackability: Stackability,
    pub existing_target: Option<TypedInventoryTarget>,
    pub write_capability: ActionCapability,
}

/// Raw item representation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ItemView {
    pub item_id: u32,
    pub tag: u8,
    pub extra: [u8; 8],
}

/// Economy values and write admission.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EconomyView {
    pub gold: u32,
    pub renown: u32,
    pub karma_shards: u32,
    pub write_capability: ActionCapability,
}

/// Campaign settings and write admission.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SettingsView {
    pub playthrough: u8,
    pub difficulty: u8,
    pub mode: u8,
    pub write_capability: ActionCapability,
}

/// Support table scope and known-pair rows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SupportsView {
    pub scope: ScopeId,
    pub pairs: Vec<SupportPairView>,
    pub write_capability: ActionCapability,
}

/// One support pair with its exact points target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SupportPairView {
    pub pair_hash: u32,
    pub points: u32,
    pub extra: u32,
    pub target: SupportEditorTarget,
    pub write_capability: ActionCapability,
}

/// One physical flag map.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FlagMapView {
    pub map_index: u32,
    pub flags: Vec<FlagOccurrenceView>,
    pub write_capability: ActionCapability,
}

/// One flag occurrence, including duplicate-hash ordinal and storage width.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FlagOccurrenceView {
    pub occurrence: u32,
    pub hash: u32,
    pub value: FlagValueState,
    pub target: FlagEditorTarget,
    pub write_capability: ActionCapability,
}

/// Committed pending change without localized labels or mutable domain data.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingChangeView {
    pub file_id: FileId,
    pub path_key: PathKey,
    pub field_id: FieldId,
    pub record_id: Option<OpaqueRecordId>,
    pub baseline: String,
    pub current: String,
}

/// Projects the complete workspace into owned DTOs.
pub(crate) fn project_workspace(
    application: &WorkspaceApplication,
    topology: Option<&ConvoyTopology>,
) -> WorkspaceSnapshot {
    let pending = application.compute_pending_changes();
    let files = application
        .documents
        .iter()
        .map(|document| project_file(application, document, topology))
        .collect();
    let pending_changes = pending
        .diffs
        .iter()
        .map(|diff| PendingChangeView {
            file_id: diff.file_id,
            path_key: diff.path_key.clone(),
            field_id: diff.field_id.clone(),
            record_id: diff.record_id,
            baseline: diff.baseline_display.clone(),
            current: diff.current_display.clone(),
        })
        .collect();

    WorkspaceSnapshot {
        binding: WorkspaceBinding::from_application(application),
        root_path: application.root_path.clone(),
        files,
        pending_changes,
    }
}

/// Projects one document and degrades unreadable sections into capability reasons.
pub(crate) fn project_file(
    application: &WorkspaceApplication,
    document: &DocumentBuffer,
    topology: Option<&ConvoyTopology>,
) -> FileSnapshot {
    let file_id = document.entry.file_id;
    let mut read_capability = file_read_capability(document);
    let write_capability = file_write_capability(document);
    let mut snapshot = FileSnapshot {
        file_id,
        path_key: document.entry.path_key.clone(),
        display_path: document.entry.display_path.clone(),
        byte_len: document.entry.byte_len,
        content_sha256: document.entry.content_sha256,
        document_generation: document.entry.document_generation,
        document_revision: document.revision,
        read_capability: read_capability.clone(),
        write_capability: write_capability.clone(),
        records: Vec::new(),
        convoy: None,
        economy: None,
        settings: None,
        supports: None,
        flags: Vec::new(),
    };

    if !document.is_domain_editable() {
        return snapshot;
    }
    let Ok(binding) = application.document_binding(file_id) else {
        snapshot.read_capability =
            add_read_failure(read_capability, file_id, ReadCategory::Document);
        return snapshot;
    };
    let Some(save) = document.working_save() else {
        snapshot.read_capability =
            add_read_failure(read_capability, file_id, ReadCategory::Document);
        return snapshot;
    };

    match save.units() {
        Ok(units) => {
            snapshot.records = project_units(document, binding, &units);
        }
        Err(_) => {
            read_capability = add_read_failure(read_capability, file_id, ReadCategory::Units);
        }
    }
    match save.convoy() {
        Ok(Some(convoy)) => {
            snapshot.convoy = Some(project_convoy(
                binding,
                document.revision,
                &convoy.slots,
                topology,
            ));
        }
        Ok(None) => {}
        Err(_) => {
            read_capability = add_read_failure(read_capability, file_id, ReadCategory::Convoy);
        }
    }
    match save.economy() {
        Ok(Some(economy)) => {
            snapshot.economy = Some(EconomyView {
                gold: economy.gold,
                renown: economy.renown,
                karma_shards: economy.karma_shards,
                write_capability: capability(
                    EditAction::Set,
                    CapabilityAccess::Writable,
                    CapabilityReason::Verified,
                ),
            });
        }
        Ok(None) => {}
        Err(_) => {
            read_capability = add_read_failure(read_capability, file_id, ReadCategory::Economy);
        }
    }
    if let Some(settings) = save.settings() {
        snapshot.settings = Some(SettingsView {
            playthrough: settings.playthrough,
            difficulty: settings.difficulty,
            mode: settings.mode,
            write_capability: capability(
                EditAction::Set,
                CapabilityAccess::Writable,
                CapabilityReason::Verified,
            ),
        });
    }
    if !document.known_support_hashes.is_empty()
        && let Some(supports) = save.supports(&document.known_support_hashes)
    {
        snapshot.supports = Some(project_supports(
            binding,
            document.revision,
            &supports.entries,
        ));
    }
    snapshot.flags = project_flags(binding, &save.flags().maps);
    snapshot.read_capability = read_capability;
    snapshot
}

fn file_read_capability(document: &DocumentBuffer) -> ActionCapability {
    match &document.entry.capability {
        FileCapability::DomainEditable if document.parsed_working.is_some() => capability(
            EditAction::Read,
            CapabilityAccess::Readable,
            CapabilityReason::Readable,
        ),
        FileCapability::DomainEditable => capability(
            EditAction::Read,
            CapabilityAccess::Unknown,
            CapabilityReason::UnknownProfile,
        ),
        FileCapability::ReadOnlyRaw | FileCapability::Excluded => capability(
            EditAction::Read,
            CapabilityAccess::ReadOnly,
            CapabilityReason::ReadOnlyScope,
        ),
        FileCapability::ProtectedAuxiliary => capability(
            EditAction::Read,
            CapabilityAccess::ReadOnly,
            CapabilityReason::ProtectedFile,
        ),
        FileCapability::UnknownFormat | FileCapability::DecodingFailed(_) => capability(
            EditAction::Read,
            CapabilityAccess::ReadOnly,
            CapabilityReason::UnknownFormat,
        ),
    }
}

fn file_write_capability(document: &DocumentBuffer) -> ActionCapability {
    match &document.entry.capability {
        FileCapability::DomainEditable if document.parsed_working.is_some() => capability(
            EditAction::Set,
            CapabilityAccess::Writable,
            CapabilityReason::Verified,
        ),
        FileCapability::DomainEditable => capability(
            EditAction::Set,
            CapabilityAccess::Unknown,
            CapabilityReason::UnknownProfile,
        ),
        FileCapability::ProtectedAuxiliary => capability(
            EditAction::Set,
            CapabilityAccess::ReadOnly,
            CapabilityReason::ProtectedFile,
        ),
        FileCapability::ReadOnlyRaw | FileCapability::Excluded => capability(
            EditAction::Set,
            CapabilityAccess::ReadOnly,
            CapabilityReason::ReadOnlyScope,
        ),
        FileCapability::UnknownFormat | FileCapability::DecodingFailed(_) => capability(
            EditAction::Set,
            CapabilityAccess::ReadOnly,
            CapabilityReason::UnknownFormat,
        ),
    }
}

fn add_read_failure(
    _existing: ActionCapability,
    _file_id: FileId,
    _category: ReadCategory,
) -> ActionCapability {
    capability(
        EditAction::Read,
        CapabilityAccess::ReadOnly,
        CapabilityReason::UnknownFormat,
    )
}

fn capability(
    action: EditAction,
    access: CapabilityAccess,
    reason: CapabilityReason,
) -> ActionCapability {
    make_capability(action, access, reason)
}

fn project_units(
    document: &DocumentBuffer,
    binding: DocumentBinding,
    units: &[UnitAggregate],
) -> Vec<UnitRecordView> {
    let mut records = Vec::with_capacity(units.len());
    for (index, record_id) in document
        .record_index
        .ordered_ids()
        .iter()
        .copied()
        .enumerate()
    {
        let Some(unit) = units.get(index) else {
            continue;
        };
        records.push(project_unit(
            binding,
            document.revision,
            record_id,
            index,
            unit,
        ));
    }
    records
}

fn project_unit(
    binding: DocumentBinding,
    document_revision: DocumentRevision,
    record_id: OpaqueRecordId,
    index: usize,
    unit: &UnitAggregate,
) -> UnitRecordView {
    let scope = ScopeId::new(
        PayloadPath::Main,
        MemberPath::block_and_indices("UnitPool", [u32::try_from(index).unwrap_or(u32::MAX)]),
    );
    let fingerprint = items_fingerprint(&unit.items);
    let carried_items = unit
        .items
        .iter()
        .enumerate()
        .filter_map(|(entry_index, item)| {
            let entry_index = u32::try_from(entry_index).ok()?;
            Some(CarriedItemView {
                entry_index,
                item_id: item.id,
                tag: item.tag,
                extra: item.extra,
                target: TypedInventoryTarget::new(
                    binding,
                    scope.clone(),
                    InventoryContainer::UnitCarried,
                    InventoryLocation::ExistingCarriedEntry {
                        record_id,
                        entry_index,
                    },
                    InventoryTargetMetadata {
                        home: None,
                        capacity: None,
                        stackability: Stackability::Unknown {
                            reason: StackabilityUnknownReason::MissingCatalogRule,
                        },
                        collection_revision: document_revision,
                        collection_fingerprint: fingerprint,
                    },
                ),
                write_capability: if item.tag == 0x61 {
                    capability(
                        EditAction::Replace,
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::ProtectedFile,
                    )
                } else {
                    capability(
                        EditAction::Replace,
                        CapabilityAccess::Writable,
                        CapabilityReason::Verified,
                    )
                },
            })
        })
        .collect();
    let carried_add_target = TypedInventoryTarget::new(
        binding,
        scope.clone(),
        InventoryContainer::UnitCarried,
        InventoryLocation::AppendCarriedEntry { record_id },
        InventoryTargetMetadata {
            home: None,
            capacity: None,
            stackability: Stackability::Unknown {
                reason: StackabilityUnknownReason::MissingCatalogRule,
            },
            collection_revision: document_revision,
            collection_fingerprint: fingerprint,
        },
    );
    let skill_lists = unit
        .skill_lists
        .iter()
        .enumerate()
        .filter_map(|(list_index, entries)| {
            let list_index = u32::try_from(list_index).ok()?;
            Some(SkillListView {
                list_index,
                entries: entries
                    .iter()
                    .enumerate()
                    .filter_map(|(entry_index, skill_id)| {
                        Some(SkillEntryView {
                            entry_index: u32::try_from(entry_index).ok()?,
                            skill_id: *skill_id,
                        })
                    })
                    .collect(),
                write_capability: match list_index {
                    0 | 1 | 5 => capability(
                        EditAction::Set,
                        CapabilityAccess::Writable,
                        CapabilityReason::Verified,
                    ),
                    _ => capability(
                        EditAction::Set,
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::ReadOnlyScope,
                    ),
                },
            })
        })
        .collect();

    UnitRecordView {
        record_id,
        person_id: unit.person_id,
        active_class: unit.active_class,
        flags: unit.flags,
        progress: unit.progress,
        stats: UnitStatsView {
            hp_gained: unit.stats.hp_gained,
            strength: unit.stats.str,
            magic: unit.stats.mag,
            dexterity: unit.stats.dex,
            speed: unit.stats.spd,
            luck: unit.stats.lck,
            defense: unit.stats.def,
            resistance: unit.stats.res,
            charm: unit.stats.cha,
        },
        level: unit.level,
        exp: unit.exp,
        hp: unit.hp,
        pending_hp: unit.pending_hp,
        hp_stock: unit.hp_stock,
        max_hp_stock: unit.max_hp_stock,
        masteries: unit
            .masteries
            .iter()
            .map(|mastery| MasteryView {
                discipline: mastery.discipline,
                exp: mastery.exp,
            })
            .collect(),
        classes: unit
            .classes
            .iter()
            .map(|class| ClassEntryView {
                class_id: class.class_id,
                value: class.value,
                flags: class.flags,
            })
            .collect(),
        carried_items,
        carried_add_target: Some(carried_add_target),
        skill_lists,
        write_capability: capability(
            EditAction::Set,
            CapabilityAccess::Writable,
            CapabilityReason::Verified,
        ),
    }
}

fn project_convoy(
    binding: DocumentBinding,
    document_revision: DocumentRevision,
    slots: &[ConvoySlot],
    topology: Option<&ConvoyTopology>,
) -> ConvoyView {
    let scope = topology
        .map(|value| value.profile().scope.clone())
        .unwrap_or_else(ScopeId::main_transporter);
    let fingerprint = convoy_fingerprint(slots);
    let observed_slots_from_document = u16::try_from(slots.len()).ok();
    let observed_slot_count = topology
        .and_then(ConvoyTopology::observed_slot_count)
        .or(observed_slots_from_document);
    let layout = topology
        .map(ConvoyTopology::layout_state)
        .unwrap_or_else(|| fallback_layout(observed_slots_from_document));
    let expected_count = topology.map_or(0, ConvoyTopology::expected_slots);
    let regular_range = topology
        .map(|value| inclusive_range(0, value.regular_slots()))
        .unwrap_or((0, 0));
    let stack_range = topology
        .map(|value| inclusive_range(value.regular_slots(), value.expected_slots()))
        .unwrap_or((0, 0));
    let add_capability = topology
        .map(|value| value.scope_capability().action(EditAction::Add).clone())
        .unwrap_or_else(|| {
            capability(
                EditAction::Add,
                CapabilityAccess::ReadOnly,
                CapabilityReason::LayoutUnknown,
            )
        });
    let replace_capability = topology
        .map(|value| value.scope_capability().action(EditAction::Replace).clone())
        .unwrap_or_else(|| {
            capability(
                EditAction::Replace,
                CapabilityAccess::ReadOnly,
                CapabilityReason::LayoutUnknown,
            )
        });
    let can_add =
        matches!(layout, ConvoyLayoutState::Initialized { .. }) && add_capability.allows_write();
    let slots: Vec<InventorySlotView> = slots
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| {
            let index = u32::try_from(index).ok()?;
            let slot_key = SlotKey::new(scope.clone(), index);
            let stackability = slot
                .item
                .as_ref()
                .and_then(|item| topology.map(|value| value.stackability(item.id)))
                .unwrap_or(Stackability::Unknown {
                    reason: StackabilityUnknownReason::MissingCatalogRule,
                });
            let (container, home, capacity) = topology
                .and_then(|value| convoy_slot_container(value, index, &stackability))
                .unwrap_or((InventoryContainer::Unknown, None, None));
            let existing_target = (!slot.is_empty()).then(|| {
                TypedInventoryTarget::new(
                    binding,
                    scope.clone(),
                    container.clone(),
                    InventoryLocation::ExistingConvoySlot {
                        slot: slot_key.clone(),
                        stackability: stackability.clone(),
                    },
                    InventoryTargetMetadata {
                        home,
                        capacity,
                        stackability: stackability.clone(),
                        collection_revision: document_revision,
                        collection_fingerprint: fingerprint,
                    },
                )
            });
            let write_capability =
                slot_write_capability(&replace_capability, index, slot, &stackability, topology);
            Some(InventorySlotView {
                slot: slot_key,
                container,
                quantity: slot.qty,
                item: slot.item.as_ref().map(item_view),
                stackability,
                existing_target,
                write_capability,
            })
        })
        .collect();

    let regular_add_target = can_add
        .then(|| first_empty_slot(slots.as_slice(), regular_range))
        .flatten()
        .map(|index| {
            let slot = SlotKey::new(scope.clone(), index);
            TypedInventoryTarget::new(
                binding,
                scope.clone(),
                InventoryContainer::ConvoyRegular,
                InventoryLocation::AddToConvoySlot { destination: slot },
                InventoryTargetMetadata {
                    home: None,
                    capacity: None,
                    stackability: Stackability::Regular,
                    collection_revision: document_revision,
                    collection_fingerprint: fingerprint,
                },
            )
        });
    let fixed_stack_add_target = can_add
        .then(|| first_empty_slot(slots.as_slice(), stack_range))
        .flatten()
        .and_then(|index| {
            let index_u16 = u16::try_from(index).ok()?;
            let ordinal = index_u16.checked_sub(topology?.regular_slots())?;
            let home = topology?.stack_home(ordinal)?;
            let slot = SlotKey::new(scope.clone(), index);
            Some(TypedInventoryTarget::new(
                binding,
                scope.clone(),
                InventoryContainer::ConvoyFixedStack {
                    home,
                    capacity: STACK_CAPACITY_131072,
                },
                InventoryLocation::AddToConvoySlot { destination: slot },
                InventoryTargetMetadata {
                    home: Some(home),
                    capacity: None,
                    stackability: Stackability::Unknown {
                        reason: StackabilityUnknownReason::MissingCatalogRule,
                    },
                    collection_revision: document_revision,
                    collection_fingerprint: fingerprint,
                },
            ))
        });
    let add_reason = (!can_add).then(|| add_capability.reason().clone());

    ConvoyView {
        scope: scope.clone(),
        topology: topology.cloned(),
        layout,
        observed_slot_count,
        expected_count,
        regular_range,
        stack_range,
        collection_revision: document_revision,
        collection_fingerprint: fingerprint,
        slots,
        add_target: regular_add_target,
        fixed_stack_add_target,
        add_reason,
        write_capability: add_capability,
    }
}

fn fallback_layout(observed_slots: Option<u16>) -> ConvoyLayoutState {
    match observed_slots {
        Some(0) => ConvoyLayoutState::Uninitialized { observed_slots: 0 },
        _ => ConvoyLayoutState::Unknown,
    }
}

fn inclusive_range(start: u16, end_exclusive: u16) -> (u16, u16) {
    (start, end_exclusive.saturating_sub(1))
}

fn convoy_slot_container(
    topology: &ConvoyTopology,
    index: u32,
    stackability: &Stackability,
) -> Option<(
    InventoryContainer,
    Option<fefw_core::domain::convoy_topology::StackHome>,
    Option<u16>,
)> {
    let index = u16::try_from(index).ok()?;
    if index < topology.regular_slots() {
        return Some((InventoryContainer::ConvoyRegular, None, None));
    }
    let ordinal = index.checked_sub(topology.regular_slots())?;
    let home = topology.stack_home(ordinal)?;
    let (target_home, capacity) = match stackability {
        Stackability::Stack { home, capacity } => (Some(*home), Some(*capacity)),
        _ => (Some(home), None),
    };
    Some((
        InventoryContainer::ConvoyFixedStack {
            home,
            capacity: capacity.unwrap_or(STACK_CAPACITY_131072),
        },
        target_home,
        capacity,
    ))
}

fn slot_write_capability(
    capability_ref: &ActionCapability,
    index: u32,
    slot: &ConvoySlot,
    stackability: &Stackability,
    topology: Option<&ConvoyTopology>,
) -> ActionCapability {
    if !capability_ref.allows_write() {
        return capability_ref.clone();
    }
    let regular_slots = topology.map_or(0, |t| u32::from(t.regular_slots()));
    if index < regular_slots && !slot.is_empty() && slot.qty != 1 {
        return make_capability(
            EditAction::Replace,
            CapabilityAccess::ReadOnly,
            CapabilityReason::Anomalous {
                observed_slots: slot.qty,
                expected_slots: 1,
            },
        );
    }
    if stackability.is_unknown() {
        make_capability(
            EditAction::Replace,
            CapabilityAccess::ReadOnly,
            CapabilityReason::MissingMetadata,
        )
    } else {
        capability_ref.clone()
    }
}

fn first_empty_slot(slots: &[InventorySlotView], range: (u16, u16)) -> Option<u32> {
    let (start, end) = range;
    if end < start {
        return None;
    }
    (u32::from(start)..=u32::from(end)).find(|&index| {
        let Ok(index) = usize::try_from(index) else {
            return false;
        };
        slots.get(index).is_some_and(|slot| slot.item.is_none())
    })
}

fn project_supports(
    binding: DocumentBinding,
    document_revision: DocumentRevision,
    entries: &std::collections::HashMap<u32, fefw_core::domain::SupportEntry>,
) -> SupportsView {
    let scope = ScopeId::new(PayloadPath::Main, MemberPath::named(["GameUserData"]));
    let collection_fingerprint = supports_fingerprint(entries);
    let mut hashes: Vec<_> = entries.keys().copied().collect();
    hashes.sort_unstable();
    let pairs = hashes
        .into_iter()
        .filter_map(|pair_hash| {
            let entry = entries.get(&pair_hash)?;
            let target = SupportEditorTarget::new(
                binding,
                scope.clone(),
                pair_hash,
                entry.points,
                entry.extra,
                document_revision,
                collection_fingerprint,
            );
            Some(SupportPairView {
                pair_hash,
                points: entry.points,
                extra: entry.extra,
                target,
                write_capability: capability(
                    EditAction::Set,
                    CapabilityAccess::Writable,
                    CapabilityReason::Verified,
                ),
            })
        })
        .collect();
    SupportsView {
        scope,
        pairs,
        write_capability: capability(
            EditAction::Set,
            CapabilityAccess::Writable,
            CapabilityReason::Verified,
        ),
    }
}

fn project_flags(
    binding: DocumentBinding,
    maps: &[fefw_core::domain::FlagMap],
) -> Vec<FlagMapView> {
    let scope = ScopeId::new(PayloadPath::Main, MemberPath::named(["GameUserData"]));
    maps.iter()
        .filter_map(|map| {
            let map_index = u32::try_from(map.map_index).ok()?;
            let mut occurrences = std::collections::BTreeMap::<u32, u32>::new();
            let flags = map
                .flags
                .iter()
                .map(|flag| {
                    let occurrence = occurrences.entry(flag.hash).or_default();
                    let value = FlagValueState {
                        is_wide: flag.is_wide,
                        value: flag.value,
                    };
                    let target = FlagEditorTarget::new(
                        binding,
                        scope.clone(),
                        map_index,
                        flag.hash,
                        *occurrence,
                        value,
                    );
                    *occurrence += 1;
                    let write_capability = if !flag.is_wide && (0..=1).contains(&flag.value) {
                        capability(
                            EditAction::Set,
                            CapabilityAccess::Writable,
                            CapabilityReason::Verified,
                        )
                    } else {
                        capability(
                            EditAction::Set,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::ReadOnlyScope,
                        )
                    };
                    FlagOccurrenceView {
                        occurrence: target.occurrence(),
                        hash: flag.hash,
                        value,
                        target,
                        write_capability,
                    }
                })
                .collect();
            Some(FlagMapView {
                map_index,
                flags,
                write_capability: capability(
                    EditAction::Set,
                    CapabilityAccess::Writable,
                    CapabilityReason::Verified,
                ),
            })
        })
        .collect()
}

pub(crate) fn items_fingerprint(items: &[CarriedItem]) -> CollectionFingerprint {
    let mut canonical = Vec::with_capacity(8 + items.len() * 14);
    canonical.extend_from_slice(&(items.len() as u64).to_le_bytes());
    for item in items {
        canonical.push(item.tag);
        canonical.extend_from_slice(&item.id.to_le_bytes());
        canonical.extend_from_slice(&item.extra);
    }
    CollectionFingerprint::from_bytes(&canonical)
}

pub(crate) fn convoy_fingerprint(slots: &[ConvoySlot]) -> CollectionFingerprint {
    let mut canonical = Vec::with_capacity(8 + slots.len() * 16);
    canonical.extend_from_slice(&(slots.len() as u64).to_le_bytes());
    for slot in slots {
        canonical.extend_from_slice(&slot.qty.to_le_bytes());
        match &slot.item {
            Some(item) => {
                canonical.push(1);
                canonical.push(item.tag);
                canonical.extend_from_slice(&item.id.to_le_bytes());
                canonical.extend_from_slice(&item.extra);
            }
            None => canonical.push(0),
        }
    }
    CollectionFingerprint::from_bytes(&canonical)
}

pub(crate) fn supports_fingerprint(
    entries: &std::collections::HashMap<u32, fefw_core::domain::SupportEntry>,
) -> CollectionFingerprint {
    let mut hashes: Vec<_> = entries.keys().copied().collect();
    hashes.sort_unstable();
    let mut canonical = Vec::with_capacity(8 + hashes.len() * 12);
    canonical.extend_from_slice(&(hashes.len() as u64).to_le_bytes());
    for hash in hashes {
        let entry = entries.get(&hash).expect("hashes came from entries");
        canonical.extend_from_slice(&hash.to_le_bytes());
        canonical.extend_from_slice(&entry.points.to_le_bytes());
        canonical.extend_from_slice(&entry.extra.to_le_bytes());
    }
    CollectionFingerprint::from_bytes(&canonical)
}

fn item_view(item: &CarriedItem) -> ItemView {
    ItemView {
        item_id: item.id,
        tag: item.tag,
        extra: item.extra,
    }
}
