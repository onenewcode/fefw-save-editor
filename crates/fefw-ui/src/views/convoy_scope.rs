//! Format-safe convoy scope projection.

use std::rc::Rc;

use crate::application::workspace::identity::{FileId, SessionId, WorkspaceId};
use crate::application::workspace::read_model::{ConvoyView, FileSnapshot, InventorySlotView};
use fefw_core::domain::convoy_topology::{
    CapabilityReason, ConvoyLayoutState, Stackability, StackabilityUnknownReason,
};

use crate::state::AppState;
use crate::ui::{ReadOnlyReason, ReadOnlyState, UnknownReason};

/// Stable per-file view-state identity for the injected convoy view state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConvoyViewStateKey {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub file_id: FileId,
}

impl ConvoyViewStateKey {
    #[must_use]
    pub const fn new(workspace_id: WorkspaceId, session_id: SessionId, file_id: FileId) -> Self {
        Self {
            workspace_id,
            session_id,
            file_id,
        }
    }

    /// Captures the active document identity when the root has one.
    #[must_use]
    pub fn from_state(state: &AppState) -> Option<Self> {
        Some(Self {
            workspace_id: state.workspace_id?,
            session_id: state.session_id?,
            file_id: state.current_file_id?,
        })
    }
}

/// Root-owned per-file state port for the convoy partition and selected slot.
///
/// The composition root owns the implementation and calls [`ConvoyViewProps::new`];
/// the view never reaches into root signals directly.
pub trait ConvoyViewStatePort {
    fn partition(&self, key: ConvoyViewStateKey) -> ConvoyPartition;
    fn set_partition(&self, key: ConvoyViewStateKey, partition: ConvoyPartition);
    fn selected_slot(&self, key: ConvoyViewStateKey) -> Option<u32>;
    fn set_selected_slot(&self, key: ConvoyViewStateKey, slot_index: Option<u32>);
}

/// Injectable props for a root-backed convoy per-file view state.
#[derive(Clone)]
pub struct ConvoyViewProps {
    state: Rc<dyn ConvoyViewStatePort>,
    key: ConvoyViewStateKey,
}

impl ConvoyViewProps {
    #[must_use]
    pub fn new(state: Rc<dyn ConvoyViewStatePort>, key: ConvoyViewStateKey) -> Self {
        Self { state, key }
    }

    #[must_use]
    pub fn partition(&self) -> ConvoyPartition {
        self.state.partition(self.key)
    }

    pub fn set_partition(&self, partition: ConvoyPartition) {
        self.state.set_partition(self.key, partition);
    }

    #[must_use]
    pub fn selected_slot(&self) -> Option<u32> {
        self.state.selected_slot(self.key)
    }

    pub fn set_selected_slot(&self, slot_index: Option<u32>) {
        self.state.set_selected_slot(self.key, slot_index);
    }
}

/// The two physical regions of the one main Transporter scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ConvoyPartition {
    /// Regular one-item-per-slot instances (`0..=998` for the 131072 layout).
    #[default]
    Regular,
    /// Fixed-home stack entries (`999..=1328` for the 131072 layout).
    Stacks,
}

impl ConvoyPartition {
    pub const ALL: [Self; 2] = [Self::Regular, Self::Stacks];

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        if index == 1 {
            Self::Stacks
        } else {
            Self::Regular
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Regular => 0,
            Self::Stacks => 1,
        }
    }

    /// Inclusive physical slot range from the declared topology.
    ///
    /// An unknown or zero-sized topology has no range; the caller must show the
    /// scope diagnostic instead of inventing an empty second warehouse.
    #[must_use]
    pub fn range(self, convoy: &ConvoyView) -> Option<(u32, u32)> {
        let (first, last) = match self {
            Self::Regular => convoy.regular_range,
            Self::Stacks => convoy.stack_range,
        };
        (convoy.expected_count > 0 && first <= last).then_some((u32::from(first), u32::from(last)))
    }

    #[must_use]
    pub fn contains(self, convoy: &ConvoyView, slot_index: u32) -> bool {
        self.range(convoy)
            .is_some_and(|(first, last)| (first..=last).contains(&slot_index))
    }
}

/// Capacity summary for one partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartitionCapacity {
    pub total: u32,
    pub occupied: u32,
}

impl PartitionCapacity {
    #[must_use]
    pub const fn free(self) -> u32 {
        self.total.saturating_sub(self.occupied)
    }
}

/// One file's topology-aware convoy scope.
#[derive(Debug, Clone)]
pub struct ConvoyScopeData {
    /// The read-model file projection that supplied the scope and identities.
    pub file: FileSnapshot,
    /// The topology-aware convoy read model.
    pub convoy: ConvoyView,
}

impl ConvoyScopeData {
    /// Projects the active document through the workspace application + catalog topology.
    #[must_use]
    pub fn load(state: &AppState) -> Option<Self> {
        let snapshot = state.active_file_snapshot()?;
        let convoy = snapshot.convoy.clone()?;
        Some(Self {
            file: snapshot,
            convoy,
        })
    }

    #[must_use]
    pub fn file_id(&self) -> FileId {
        self.file.file_id
    }

    #[must_use]
    pub fn layout(&self) -> ConvoyLayoutState {
        self.convoy.layout.clone()
    }

    #[must_use]
    pub fn capacity(&self, partition: ConvoyPartition) -> PartitionCapacity {
        let Some((first, last)) = partition.range(&self.convoy) else {
            return PartitionCapacity {
                total: 0,
                occupied: 0,
            };
        };
        let occupied = self
            .convoy
            .slots
            .iter()
            .filter(|slot| (first..=last).contains(&slot.slot.index()) && slot.item.is_some())
            .count();
        PartitionCapacity {
            total: last.saturating_sub(first).saturating_add(1),
            occupied: u32::try_from(occupied).unwrap_or(u32::MAX),
        }
    }

    /// Slots in one physical partition, in payload order.
    #[must_use]
    pub fn slots(&self, partition: ConvoyPartition) -> Vec<&InventorySlotView> {
        let Some((first, last)) = partition.range(&self.convoy) else {
            return Vec::new();
        };
        self.convoy
            .slots
            .iter()
            .filter(|slot| (first..=last).contains(&slot.slot.index()))
            .collect()
    }

    #[must_use]
    pub fn slot(&self, index: u32) -> Option<&InventorySlotView> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.convoy.slots.get(index))
    }

    /// The scope-level capability presentation.
    ///
    /// A valid layout is not a write admission: the injected mock topology has
    /// no catalog fingerprint, and the real catalog rules remain unwired.
    #[must_use]
    pub fn read_only_state(&self) -> ReadOnlyState {
        let subject = self.convoy.scope.canonical();
        match self.convoy.layout {
            ConvoyLayoutState::Uninitialized { .. } => ReadOnlyState::ReadOnly {
                reason: ReadOnlyReason::Capability {
                    action: "Write".to_owned(),
                    subject,
                },
            },
            ConvoyLayoutState::Anomalous { .. } => ReadOnlyState::Unknown {
                reason: UnknownReason::UnknownValue { subject },
            },
            ConvoyLayoutState::Unknown => ReadOnlyState::Unknown {
                reason: UnknownReason::MissingMetadata { subject },
            },
            ConvoyLayoutState::Initialized { .. } => {
                if self.convoy.write_capability.allows_write() {
                    ReadOnlyState::Editable
                } else {
                    match self.convoy.write_capability.reason() {
                        CapabilityReason::VersionMismatch
                        | CapabilityReason::MissingMetadata
                        | CapabilityReason::UnknownMetadata
                        | CapabilityReason::UnknownCatalogFingerprint => ReadOnlyState::Unknown {
                            reason: UnknownReason::MissingMetadata { subject },
                        },
                        _ => ReadOnlyState::ReadOnly {
                            reason: ReadOnlyReason::Capability {
                                action: "Write".to_owned(),
                                subject,
                            },
                        },
                    }
                }
            }
        }
    }

    /// Locale-keyed explanation for the scope state.
    ///
    /// The caller resolves the key through `AppState::t`; this module never
    /// stores display English for the layout diagnostic.
    #[must_use]
    pub fn layout_detail(&self) -> ConvoyLayoutDetail {
        match self.convoy.layout {
            ConvoyLayoutState::Uninitialized { observed_slots } => {
                ConvoyLayoutDetail::Uninitialized { observed_slots }
            }
            ConvoyLayoutState::Anomalous {
                observed_slots,
                expected_slots,
            } => ConvoyLayoutDetail::Anomalous {
                observed_slots,
                expected_slots,
            },
            ConvoyLayoutState::Unknown => ConvoyLayoutDetail::Unknown,
            ConvoyLayoutState::Initialized { observed_slots } => {
                if self.convoy.write_capability.allows_write() {
                    ConvoyLayoutDetail::Initialized { observed_slots }
                } else {
                    ConvoyLayoutDetail::InitializedPreview { observed_slots }
                }
            }
        }
    }
}

/// Typed layout diagnostic whose text comes from a registered locale key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvoyLayoutDetail {
    Uninitialized {
        observed_slots: u16,
    },
    Anomalous {
        observed_slots: u16,
        expected_slots: u16,
    },
    Unknown,
    Initialized {
        observed_slots: u16,
    },
    InitializedPreview {
        observed_slots: u16,
    },
}

impl ConvoyLayoutDetail {
    /// Exact locale key requested from the app root.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Uninitialized { .. } => "convoy.rule.layout_uninitialized",
            Self::Anomalous { .. } => "convoy.rule.layout_anomalous",
            Self::Unknown => "convoy.rule.layout_unknown",
            Self::Initialized { .. } => "convoy.rule.layout_initialized",
            Self::InitializedPreview { .. } => "convoy.rule.layout_initialized_preview",
        }
    }

    /// Placeholder values consumed by the registered template.
    #[must_use]
    pub fn placeholders(self) -> Vec<(&'static str, String)> {
        match self {
            Self::Uninitialized { observed_slots }
            | Self::Initialized { observed_slots }
            | Self::InitializedPreview { observed_slots } => {
                vec![("observed", observed_slots.to_string())]
            }
            Self::Anomalous {
                observed_slots,
                expected_slots,
            } => vec![
                ("observed", observed_slots.to_string()),
                ("expected", expected_slots.to_string()),
            ],
            Self::Unknown => Vec::new(),
        }
    }
}

/// Typed diagnostic for a document with no readable convoy scope.
#[must_use]
pub fn missing_scope_detail() -> ConvoyReasonDetail {
    ConvoyReasonDetail::plain("convoy.scope.missing")
}

/// Typed locale copy for one convoy diagnostic.
///
/// The feature layer never stores English diagnostic text. The keys ship in every
/// locale; the view fills placeholders through `AppState::t` and `render_detail`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyReasonDetail {
    pub key: &'static str,
    pub placeholders: Vec<(&'static str, String)>,
}

impl ConvoyReasonDetail {
    #[must_use]
    pub const fn plain(key: &'static str) -> Self {
        Self {
            key,
            placeholders: Vec::new(),
        }
    }

    #[must_use]
    pub fn one(key: &'static str, name: &'static str, value: impl Into<String>) -> Self {
        Self {
            key,
            placeholders: vec![(name, value.into())],
        }
    }
}

/// Resolves a topology capability reason to a locale key and typed placeholders.
#[must_use]
pub fn capability_reason_detail(reason: &CapabilityReason) -> ConvoyReasonDetail {
    match reason {
        CapabilityReason::UnknownProfile => {
            ConvoyReasonDetail::plain("convoy.capability.unknown_profile")
        }
        CapabilityReason::UnknownFormat => {
            ConvoyReasonDetail::plain("convoy.capability.unknown_format")
        }
        CapabilityReason::UnsupportedBuild => {
            ConvoyReasonDetail::plain("convoy.capability.unsupported_build")
        }
        CapabilityReason::MissingMetadata | CapabilityReason::UnknownMetadata => {
            ConvoyReasonDetail::plain("convoy.capability.missing_metadata")
        }
        CapabilityReason::UnknownScope => {
            ConvoyReasonDetail::plain("convoy.capability.unknown_scope")
        }
        CapabilityReason::ReadOnlyScope => {
            ConvoyReasonDetail::plain("convoy.capability.read_only_scope")
        }
        CapabilityReason::NoTopology => ConvoyReasonDetail::plain("convoy.capability.no_topology"),
        CapabilityReason::NoCodec => ConvoyReasonDetail::plain("convoy.capability.no_codec"),
        CapabilityReason::VersionMismatch => {
            ConvoyReasonDetail::plain("convoy.capability.version_mismatch")
        }
        CapabilityReason::UnknownCatalogFingerprint => {
            ConvoyReasonDetail::plain("convoy.capability.unknown_catalog_fingerprint")
        }
        CapabilityReason::Uninitialized { observed_slots } => ConvoyReasonDetail::one(
            "convoy.capability.uninitialized",
            "observed",
            observed_slots.to_string(),
        ),
        CapabilityReason::Anomalous {
            observed_slots,
            expected_slots,
        } => ConvoyReasonDetail {
            key: "convoy.capability.anomalous",
            placeholders: vec![
                ("observed", observed_slots.to_string()),
                ("expected", expected_slots.to_string()),
            ],
        },
        CapabilityReason::LayoutUnknown => {
            ConvoyReasonDetail::plain("convoy.capability.layout_unknown")
        }
        CapabilityReason::MissingBlock { scope } => ConvoyReasonDetail::one(
            "convoy.capability.missing_block",
            "scope",
            scope.canonical(),
        ),
        CapabilityReason::MissingRecord { record_id, .. } => ConvoyReasonDetail::one(
            "convoy.capability.missing_record",
            "record",
            record_id.to_string(),
        ),
        CapabilityReason::ProtectedFile => {
            ConvoyReasonDetail::plain("convoy.capability.protected_file")
        }
        CapabilityReason::Readable => ConvoyReasonDetail::plain("convoy.capability.readable"),
        CapabilityReason::Verified => ConvoyReasonDetail::plain("convoy.capability.verified"),
        CapabilityReason::Other(_) => ConvoyReasonDetail::plain("convoy.capability.other"),
    }
}

/// Resolves unknown stackability to a locale key without defaulting a partition.
#[must_use]
pub fn stackability_unknown_detail(reason: &StackabilityUnknownReason) -> ConvoyReasonDetail {
    let key = match reason {
        StackabilityUnknownReason::MissingCatalogRule => {
            "convoy.stackability.unknown.missing_catalog_rule"
        }
        StackabilityUnknownReason::UnknownProfile => "convoy.stackability.unknown.unknown_profile",
        StackabilityUnknownReason::IncompleteProfile => {
            "convoy.stackability.unknown.incomplete_profile"
        }
        StackabilityUnknownReason::UnknownCodecVersion => {
            "convoy.stackability.unknown.unknown_codec_version"
        }
        StackabilityUnknownReason::UnknownSaveVersion => {
            "convoy.stackability.unknown.unknown_save_version"
        }
        StackabilityUnknownReason::UnknownCatalogFingerprint => {
            "convoy.stackability.unknown.unknown_catalog_fingerprint"
        }
    };
    ConvoyReasonDetail::plain(key)
}

/// Resolves a stack rule description to a locale key and typed placeholders.
#[must_use]
pub fn stackability_detail(stackability: &Stackability) -> ConvoyReasonDetail {
    match stackability {
        Stackability::Regular => ConvoyReasonDetail::plain("convoy.stackability.regular"),
        Stackability::Stack { home, capacity } => ConvoyReasonDetail {
            key: "convoy.stackability.stack",
            placeholders: vec![
                ("slot", (home.slot().saturating_add(1)).to_string()),
                ("ordinal", home.ordinal().to_string()),
                ("capacity", capacity.to_string()),
            ],
        },
        Stackability::Unknown { reason } => ConvoyReasonDetail {
            key: "convoy.stackability.unknown",
            placeholders: vec![("reason", stackability_unknown_detail(reason).key.to_owned())],
        },
    }
}

/// Regular-slot quantity anomaly diagnostic.
#[must_use]
pub fn regular_quantity_anomaly_detail(quantity: u16) -> ConvoyReasonDetail {
    ConvoyReasonDetail::one(
        "convoy.rule.quantity_anomaly",
        "quantity",
        quantity.to_string(),
    )
}
