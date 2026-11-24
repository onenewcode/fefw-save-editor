//! Read-only convoy scope projection for the F05 view.
//!
//! The W0/W1 application read model is the source of slot, home, stackability
//! and capability identities. The UI still has no composition-root wiring that
//! injects the catalog-bridge topology into `WorkspaceApplication`; this module
//! therefore builds a clearly-labelled source-confirmed display topology with an
//! unknown catalog fingerprint. That keeps the 999 + 330 layout inspectable
//! while every write remains read-only until WP00/WP02 wire the real profile.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use fefw_core::app::workspace::identity::{FileId, SessionId, WorkspaceId};
use fefw_core::app::workspace::operations::WorkspaceApplication;
use fefw_core::app::workspace::read_model::{ConvoyView, FileSnapshot, InventorySlotView};
use fefw_core::app::workspace::session::WorkspaceSession;
use fefw_core::domain::convoy_topology::{
    CapabilityReason, CatalogFingerprint, ConvoyLayoutState, ConvoyTopology, EvidenceLevel,
    EvidenceProfile, FormatFamily, ScopeId, Stackability, StackabilityUnknownReason,
};

use crate::state::AppState;
use crate::ui::{EvidenceReason, ReadOnlyReason, ReadOnlyState, UnknownReason};

/// Stable per-file view-state identity for the temporary compatibility store.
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
/// WP00 owns the real implementation and calls [`ConvoyViewProps::new`] from
/// the composition root. The view never reaches into root signals directly.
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

    /// Temporary compatibility path used until WP00 passes root-owned props.
    ///
    /// This is a thread-local fallback, not the per-file state owner. WP00 must
    /// replace the call site with [`ConvoyViewProps::new`].
    #[must_use]
    pub fn temporary(state: &AppState) -> Option<Self> {
        let key = ConvoyViewStateKey::from_state(state)?;
        Some(Self {
            state: Rc::new(TemporaryConvoyViewState),
            key,
        })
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

#[derive(Debug, Clone, Copy, Default)]
struct TemporaryConvoyViewMemory {
    partition: ConvoyPartition,
    selected_slot: Option<u32>,
}

thread_local! {
    static TEMPORARY_VIEW_STATE: RefCell<HashMap<ConvoyViewStateKey, TemporaryConvoyViewMemory>> =
        RefCell::new(HashMap::new());
}

struct TemporaryConvoyViewState;

impl ConvoyViewStatePort for TemporaryConvoyViewState {
    fn partition(&self, key: ConvoyViewStateKey) -> ConvoyPartition {
        TEMPORARY_VIEW_STATE.with(|state| {
            state
                .borrow()
                .get(&key)
                .copied()
                .unwrap_or_default()
                .partition
        })
    }

    fn set_partition(&self, key: ConvoyViewStateKey, partition: ConvoyPartition) {
        TEMPORARY_VIEW_STATE.with(|state| {
            state.borrow_mut().entry(key).or_default().partition = partition;
        });
    }

    fn selected_slot(&self, key: ConvoyViewStateKey) -> Option<u32> {
        TEMPORARY_VIEW_STATE.with(|state| {
            state
                .borrow()
                .get(&key)
                .and_then(|memory| memory.selected_slot)
        })
    }

    fn set_selected_slot(&self, key: ConvoyViewStateKey, slot_index: Option<u32>) {
        TEMPORARY_VIEW_STATE.with(|state| {
            state.borrow_mut().entry(key).or_default().selected_slot = slot_index;
        });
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
    /// Projects the active document through the existing read model.
    ///
    /// The temporary single-document session only serves `file_snapshot`; it is
    /// never installed back into `AppState` and cannot publish edits.
    #[must_use]
    pub fn load(state: &AppState) -> Option<Self> {
        let session = state.session.as_ref()?;
        let file_id = state.current_file_id?;
        let observed = observed_slot_count(session, file_id);
        let topology = display_topology(observed);
        let document = session.get_document(file_id)?.clone();
        let projection_session = WorkspaceSession {
            workspace_id: session.workspace_id,
            session_id: session.session_id,
            folder_generation: session.folder_generation,
            root_path: session.root_path.clone(),
            coverage: session.coverage.clone(),
            documents: vec![document],
            session_revision: session.session_revision,
            baseline_manifest_hash: session.baseline_manifest_hash,
        };
        let snapshot = WorkspaceApplication::from_session(projection_session)
            .with_topology(topology)
            .file_snapshot(file_id)
            .ok()?;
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
                        CapabilityReason::VersionMismatch => ReadOnlyState::Unknown {
                            reason: UnknownReason::MissingMetadata { subject },
                        },
                        CapabilityReason::UnknownCatalogFingerprint => {
                            ReadOnlyState::EvidenceRequired {
                                reason: EvidenceReason::Catalog { subject },
                            }
                        }
                        _ => ReadOnlyState::EvidenceRequired {
                            reason: EvidenceReason::Scope { subject },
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
    /// Exact locale key requested from WP00.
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

/// The W1 display topology.
///
/// This is explicitly a source-confirmed layout preview with an unknown
/// catalog fingerprint. It is not a catalog rule conversion and never admits a
/// write. WP00 must replace it with the composition-root bridge result.
#[must_use]
pub fn display_topology(observed_slot_count: Option<u16>) -> ConvoyTopology {
    ConvoyTopology::try_new_131072(
        EvidenceProfile::new(
            "w1-topology-preview",
            None,
            FormatFamily::Transporter999Plus330,
            1,
            ScopeId::main_transporter(),
            CatalogFingerprint::UNKNOWN,
            EvidenceLevel::SourceConfirmed,
        ),
        observed_slot_count,
        [],
    )
    .unwrap_or_else(|_| ConvoyTopology::unknown())
}

fn observed_slot_count(session: &WorkspaceSession, file_id: FileId) -> Option<u16> {
    session
        .get_document(file_id)?
        .working_save()
        .ok()?
        .convoy()
        .ok()
        .flatten()
        .and_then(|convoy| u16::try_from(convoy.slots.len()).ok())
}

/// Typed locale copy for one convoy diagnostic.
///
/// The feature layer never stores English diagnostic text. WP00 registers the
/// keys in every shipped locale; the view fills placeholders through
/// `AppState::t` and `render_detail`.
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
        CapabilityReason::EvidenceRequired { action, .. } => ConvoyReasonDetail::one(
            "convoy.capability.evidence_required",
            "action",
            format!("{action:?}"),
        ),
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
        StackabilityUnknownReason::UnverifiedProfile => {
            "convoy.stackability.unknown.unverified_profile"
        }
        StackabilityUnknownReason::UnverifiedRule => "convoy.stackability.unknown.unverified_rule",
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
