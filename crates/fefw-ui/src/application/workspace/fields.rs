//! Numeric field targets and validated, revision-bound candidates for atomic workspace edits.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use thiserror::Error;

use super::document::{DocumentBuffer, DocumentRevision, RecordIndex};
use super::editing::EditIntent;
use super::{
    DocumentGeneration, FieldId, FileId, FolderGeneration, OpaqueRecordId, SessionId,
    WorkspaceApplication, WorkspaceId,
};
use fefw_core::domain::convoy_topology::STACK_CAPACITY_131072;
use fefw_core::domain::unit::{UnitAggregate, UnitStats};
use fefw_core::domain::{GameSettings, SaveFile};
use fefw_core::error::SaveError;

/// A gained unit statistic with a stable field key and array position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum UnitStat {
    /// HP gained through level-ups.
    HpGained,
    /// Strength.
    Strength,
    /// Magic.
    Magic,
    /// Dexterity.
    Dexterity,
    /// Speed.
    Speed,
    /// Luck.
    Luck,
    /// Defense.
    Defense,
    /// Resistance.
    Resistance,
    /// Charm.
    Charm,
}

impl UnitStat {
    fn key(self) -> &'static str {
        match self {
            Self::HpGained => "unit.stats.hp_gained",
            Self::Strength => "unit.stats.str",
            Self::Magic => "unit.stats.mag",
            Self::Dexterity => "unit.stats.dex",
            Self::Speed => "unit.stats.spd",
            Self::Luck => "unit.stats.lck",
            Self::Defense => "unit.stats.def",
            Self::Resistance => "unit.stats.res",
            Self::Charm => "unit.stats.cha",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::HpGained => 0,
            Self::Strength => 1,
            Self::Magic => 2,
            Self::Dexterity => 3,
            Self::Speed => 4,
            Self::Luck => 5,
            Self::Defense => 6,
            Self::Resistance => 7,
            Self::Charm => 8,
        }
    }
}

/// A numeric document resource, campaign rule, or stable unit leaf field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum NumericField {
    /// Treasury gold, from zero through 9,999,999.
    Gold,
    /// Renown points, from zero through 999,999.
    Renown,
    /// Karma shards, from zero through 999,999.
    Karma,
    /// Campaign difficulty: normal, hard, or maddening (zero through two).
    Difficulty,
    /// Campaign mode: casual or classic (zero or one).
    Mode,
    /// Playthrough number, from one through 99.
    Playthrough,
    /// Unit level, from one through 99.
    UnitLevel,
    /// Unit EXP within the current level, from zero through 99.
    UnitExp,
    /// Current unit HP (`+64`, `u8`), from zero through 255.
    UnitHpCurrent,
    /// One gained unit statistic, from zero through 50.
    UnitStat(UnitStat),
    /// One existing weapon or tactical mastery EXP entry, from zero through 2560.
    UnitMastery(usize),
    /// Quantity in one occupied fixed-home stack slot, from one through the profile capacity.
    ConvoyQuantity(usize),
}

impl NumericField {
    /// Return the same leaf-field key used by the pending-change comparison.
    #[must_use]
    pub fn field_id(self) -> FieldId {
        FieldId::new(self.key().into_owned())
    }

    /// Return the inclusive application limits checked before numeric conversion.
    #[must_use]
    pub fn bounds(self) -> (i64, i64) {
        match self {
            Self::Gold => (0, 9_999_999),
            Self::Renown | Self::Karma => (0, 999_999),
            Self::Difficulty => (0, 2),
            Self::Mode => (0, 1),
            Self::Playthrough => (1, 99),
            Self::UnitLevel => (1, 99),
            Self::UnitExp => (0, 99),
            Self::UnitHpCurrent => (0, 255),
            Self::UnitStat(_) => (0, 50),
            Self::UnitMastery(_) => (0, 2560),
            Self::ConvoyQuantity(_) => (1, i64::from(STACK_CAPACITY_131072)),
        }
    }

    fn key(self) -> Cow<'static, str> {
        match self {
            Self::Gold => Cow::Borrowed("economy.gold"),
            Self::Renown => Cow::Borrowed("economy.renown"),
            Self::Karma => Cow::Borrowed("economy.karma"),
            Self::Difficulty => Cow::Borrowed("settings.difficulty"),
            Self::Mode => Cow::Borrowed("settings.mode"),
            Self::Playthrough => Cow::Borrowed("settings.playthrough"),
            Self::UnitLevel => Cow::Borrowed("unit.level"),
            Self::UnitExp => Cow::Borrowed("unit.exp"),
            Self::UnitHpCurrent => Cow::Borrowed("unit.hp.current"),
            Self::UnitStat(stat) => Cow::Borrowed(stat.key()),
            Self::UnitMastery(index) => Cow::Owned(format!("unit.mastery.{index}")),
            Self::ConvoyQuantity(slot_idx) => Cow::Owned(format!("convoy.slot.{slot_idx}.qty")),
        }
    }

    fn targets_record(self) -> bool {
        matches!(
            self,
            Self::UnitLevel
                | Self::UnitExp
                | Self::UnitHpCurrent
                | Self::UnitStat(_)
                | Self::UnitMastery(_)
        )
    }
}

impl fmt::Display for NumericField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.key().as_ref())
    }
}

/// A field's complete identity, independent of the currently selected file or row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldTarget {
    /// Persistent workspace identity that owns this file.
    pub workspace_id: WorkspaceId,
    /// Ephemeral session in which the target was resolved.
    pub session_id: SessionId,
    /// Accepted folder-content generation.
    pub folder_generation: FolderGeneration,
    /// Registered source file identity.
    pub file_id: FileId,
    /// Accepted source-content generation.
    pub document_generation: DocumentGeneration,
    /// Record identity; document-level resources and rules require `None`.
    pub record_id: Option<OpaqueRecordId>,
    /// Numeric leaf field within the target.
    pub field: NumericField,
}

/// An observed field value and the document revision from which it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumericSnapshot {
    /// Fully resolved source target.
    pub target: FieldTarget,
    /// Actual stored value, including values outside the editable range.
    pub value: i64,
    /// Observation metadata, not a long-lived draft's mutation precondition.
    pub document_revision: DocumentRevision,
}

/// A complete numeric value requested against a previously observed field value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumericEdit {
    /// Fully resolved source target.
    pub target: FieldTarget,
    /// The value editing started from; unrelated field changes remain admissible.
    pub expected_value: i64,
    /// Requested value, checked against the field's inclusive limits.
    pub value: i64,
}

/// Published files and the resulting session revision for one numeric batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericBatchOutcome {
    /// Files whose content changed, sorted by file identity without duplicates.
    pub changed_files: Vec<FileId>,
    /// Unchanged for an empty batch or a batch whose values were already applied.
    pub session_revision: u64,
}

/// A private set of validated candidates, consumed by atomic publication.
///
/// Preparation performs no writes to the application or filesystem. The owned result
/// can cross a worker-thread boundary; publication rejects any changed binding.
#[derive(Debug)]
#[must_use = "prepared numeric edits have no effect until published"]
pub struct PreparedNumericEdits {
    workspace_id: WorkspaceId,
    session_id: SessionId,
    folder_generation: FolderGeneration,
    session_revision: u64,
    document_revisions: BTreeMap<FileId, (DocumentGeneration, DocumentRevision)>,
    targets: Vec<FieldTarget>,
    candidates: Vec<NumericDocumentCandidate>,
}

#[derive(Debug)]
struct NumericDocumentCandidate {
    file_id: FileId,
    save: SaveFile,
    record_index: RecordIndex,
    revision: DocumentRevision,
}

/// A numeric target, validation, read-back, or candidate publication failure.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum NumericEditError {
    /// The target or prepared batch belongs to another persistent workspace.
    #[error("workspace changed from {expected} to {actual}")]
    WorkspaceChanged {
        /// Identity captured by the target or preparation.
        expected: WorkspaceId,
        /// Current workspace identity.
        actual: WorkspaceId,
    },
    /// A target or prepared batch belongs to an earlier session.
    #[error("session changed from {expected} to {actual}")]
    SessionChanged {
        /// Session captured by the target or preparation.
        expected: SessionId,
        /// Current session identity.
        actual: SessionId,
    },
    /// Accepted folder contents changed after target resolution or preparation.
    #[error("folder generation changed from {expected:?} to {actual:?}")]
    FolderGenerationChanged {
        /// Generation captured by the target or preparation.
        expected: FolderGeneration,
        /// Current accepted generation.
        actual: FolderGeneration,
    },
    /// The registered source document no longer exists in this application.
    #[error("document {file_id} does not exist")]
    MissingDocument {
        /// Missing source identity.
        file_id: FileId,
    },
    /// The source document cannot currently accept domain edits.
    #[error("document {file_id} is not domain editable")]
    ReadOnly {
        /// Protected or otherwise unavailable source identity.
        file_id: FileId,
    },
    /// A document-level numeric field was incorrectly given a record identity.
    #[error("field {field} in {file_id} does not target a record", field = .target.field, file_id = .target.file_id)]
    UnexpectedRecord {
        /// Invalid document-level target.
        target: FieldTarget,
    },
    /// A unit field was resolved without its stable record identity.
    #[error("field {field} in {file_id} requires a record target", field = .target.field, file_id = .target.file_id)]
    MissingRecordTarget {
        /// Invalid field target.
        target: FieldTarget,
    },
    /// The stable record identity is no longer present in this document.
    #[error("record {record_id:?} for field {field} does not exist in {file_id}", record_id = .target.record_id, field = .target.field, file_id = .target.file_id)]
    RecordNotFound {
        /// Invalid field target.
        target: FieldTarget,
    },
    /// The file does not contain a readable value for this numeric field.
    #[error("field {field} is unavailable in {file_id}", field = .target.field, file_id = .target.file_id)]
    UnavailableField {
        /// Field whose data block or recognized representation is absent.
        target: FieldTarget,
    },
    /// Accepted source contents changed after this target was resolved.
    #[error("document {file_id} generation changed from {expected:?} to {actual:?}")]
    DocumentGenerationChanged {
        /// Source identity.
        file_id: FileId,
        /// Generation captured by the target or preparation.
        expected: DocumentGeneration,
        /// Current source generation.
        actual: DocumentGeneration,
    },
    /// One batch requested the same field more than once.
    #[error("field {field} in {file_id} occurs more than once", field = .target.field, file_id = .target.file_id)]
    DuplicateField {
        /// Repeated target, including its source identity.
        target: FieldTarget,
    },
    /// The requested value lies outside the field's supported application range.
    #[error("field {field} in {file_id} requires {min}..={max}, received {value}", field = .target.field, file_id = .target.file_id)]
    OutOfRange {
        /// Field whose range was violated.
        target: FieldTarget,
        /// Requested value, before any numeric conversion.
        value: i64,
        /// Inclusive minimum.
        min: i64,
        /// Inclusive maximum.
        max: i64,
    },
    /// The field changed since the caller started editing its value.
    #[error("field {field} in {file_id} changed from {expected} to {actual}", field = .target.field, file_id = .target.file_id)]
    ValueConflict {
        /// Conflicting source field.
        target: FieldTarget,
        /// Caller-observed starting value.
        expected: i64,
        /// Current applied value.
        actual: i64,
    },
    /// Another core publication invalidated an already prepared batch.
    #[error("session revision changed from {expected} to {actual}")]
    StaleSessionRevision {
        /// Revision captured by preparation.
        expected: u64,
        /// Current core revision.
        actual: u64,
    },
    /// The session's registered document set changed after preparation.
    #[error("the document set changed after numeric edit preparation")]
    DocumentSetChanged,
    /// A working document changed after preparation, even without a session change.
    #[error("document {file_id} revision changed from {expected:?} to {actual:?}")]
    StaleDocumentRevision {
        /// Changed document identity.
        file_id: FileId,
        /// Revision captured by preparation.
        expected: DocumentRevision,
        /// Current working revision.
        actual: DocumentRevision,
    },
    /// The source or candidate could not pass domain or codec validation.
    #[error("document {file_id} failed numeric edit validation: {source}")]
    InvalidDocument {
        /// Source identity whose interpretation or serialization failed.
        file_id: FileId,
        /// Original domain or codec failure.
        #[source]
        source: SaveError,
    },
    /// Codec read-back did not retain a requested field value.
    #[error("field {field} in {file_id} read back as {actual}, expected {expected}", field = .target.field, file_id = .target.file_id)]
    ReadBackMismatch {
        /// Field whose serialized value did not match the candidate.
        target: FieldTarget,
        /// Validated requested value.
        expected: i64,
        /// Value decoded from the encoded candidate.
        actual: i64,
    },
    /// A revision cannot be advanced without wrapping and reusing an old value.
    #[error("numeric edit revision is exhausted for {file_id:?}")]
    RevisionExhausted {
        /// Document identity, or `None` for the session revision.
        file_id: Option<FileId>,
    },
}

impl WorkspaceApplication {
    /// Resolve, validate, and publish one numeric batch atomically.
    ///
    /// # Errors
    ///
    /// Returns target resolution, range, revision, domain, or codec failures
    /// without partially publishing the batch.
    pub(crate) fn apply_numeric_batch(
        &mut self,
        file_id: FileId,
        record_id: Option<OpaqueRecordId>,
        edits: &[(NumericField, i64)],
    ) -> Result<NumericBatchOutcome, NumericEditError> {
        let mut prepared_edits = Vec::with_capacity(edits.len());
        for &(field, value) in edits {
            let target = match record_id {
                Some(record_id) => {
                    self.resolve_record_numeric_field_target(file_id, record_id, field)
                }
                None => self.resolve_numeric_field_target(file_id, field),
            }?;
            let snapshot = self.read_numeric(&target)?;
            prepared_edits.push(NumericEdit {
                target,
                expected_value: snapshot.value,
                value,
            });
        }

        let prepared = self.prepare_numeric_edits(&prepared_edits)?;
        self.publish_numeric_edits(prepared)
    }

    /// Resolve an existing editable numeric field in the current content generation.
    ///
    /// # Errors
    ///
    /// Returns a structured missing-document, read-only, unavailable-field, or
    /// domain-reading error. An absent value is never substituted with zero.
    pub fn resolve_numeric_field_target(
        &self,
        file_id: FileId,
        field: NumericField,
    ) -> Result<FieldTarget, NumericEditError> {
        let document = self.numeric_document(file_id)?;
        let target = FieldTarget {
            workspace_id: self.workspace_id,
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            file_id,
            document_generation: document.entry.document_generation,
            record_id: None,
            field,
        };
        self.read_numeric(&target)?;
        Ok(target)
    }

    /// Resolve an existing editable unit field through its stable record identity.
    ///
    /// # Errors
    ///
    /// Returns the same structured boundary and availability failures as
    /// [`Self::resolve_numeric_field_target`], plus a missing or stale record target.
    pub fn resolve_record_numeric_field_target(
        &self,
        file_id: FileId,
        record_id: OpaqueRecordId,
        field: NumericField,
    ) -> Result<FieldTarget, NumericEditError> {
        let document = self.numeric_document(file_id)?;
        let target = FieldTarget {
            workspace_id: self.workspace_id,
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            file_id,
            document_generation: document.entry.document_generation,
            record_id: Some(record_id),
            field,
        };
        self.read_numeric(&target)?;
        Ok(target)
    }

    /// Read a field without requiring the document revision observed by an older draft.
    ///
    /// # Errors
    ///
    /// Rejects mismatched workspace/session/content identities, record targets for
    /// document fields, missing or read-only documents, and unavailable field data.
    pub fn read_numeric(&self, target: &FieldTarget) -> Result<NumericSnapshot, NumericEditError> {
        self.validate_numeric_identity(
            target.workspace_id,
            target.session_id,
            target.folder_generation,
        )?;
        match (target.field.targets_record(), target.record_id) {
            (false, Some(_)) => {
                return Err(NumericEditError::UnexpectedRecord { target: *target });
            }
            (true, None) => {
                return Err(NumericEditError::MissingRecordTarget { target: *target });
            }
            _ => {}
        }
        let document = self.numeric_document(target.file_id)?;
        validate_document_generation(document, target.document_generation)?;
        let save = document
            .save_for_edit()
            .map_err(|source| invalid_document(target.file_id, source))?;
        Ok(NumericSnapshot {
            target: *target,
            value: numeric_value(save, &document.record_index, target)?,
            document_revision: document.revision,
        })
    }

    /// Validate complete numeric edits and build private candidates for every touched file.
    ///
    /// Related campaign settings are merged into one intent per file. Domain
    /// mutations run on deliberate private copies, followed by codec read-back.
    /// No application state or revision changes during preparation.
    ///
    /// # Errors
    ///
    /// Rejects duplicate fields, invalid targets, out-of-range values, changed
    /// starting values, revision exhaustion, and domain or codec failures. Every
    /// failure leaves all original documents untouched.
    pub fn prepare_numeric_edits(
        &self,
        edits: &[NumericEdit],
    ) -> Result<PreparedNumericEdits, NumericEditError> {
        let mut seen = BTreeSet::new();
        let mut by_file: BTreeMap<FileId, Vec<NumericEdit>> = BTreeMap::new();
        for edit in edits {
            if !seen.insert(edit.target) {
                return Err(NumericEditError::DuplicateField {
                    target: edit.target,
                });
            }
            let snapshot = self.read_numeric(&edit.target)?;
            validate_numeric_range(edit)?;
            if snapshot.value != edit.expected_value {
                return Err(NumericEditError::ValueConflict {
                    target: edit.target,
                    expected: edit.expected_value,
                    actual: snapshot.value,
                });
            }
            by_file.entry(edit.target.file_id).or_default().push(*edit);
        }

        let mut candidates = Vec::with_capacity(by_file.len());
        for (file_id, file_edits) in by_file {
            let document = self.numeric_document(file_id)?;
            let original = document
                .save_for_edit()
                .map_err(|source| invalid_document(file_id, source))?;
            if file_edits
                .iter()
                .all(|edit| edit.value == edit.expected_value)
            {
                validate_numeric_candidate(original, &document.record_index, &file_edits)?;
                continue;
            }

            // Only candidate copies are mutable until every file has validated.
            let mut save = original.clone();
            let mut record_index = document.record_index.clone();
            let intents = numeric_intents(&save, &record_index, &file_edits)?;
            for intent in intents {
                intent
                    .execute_candidate(&mut save, &mut record_index)
                    .map_err(|source| invalid_document(file_id, source))?;
            }
            validate_numeric_candidate(&save, &record_index, &file_edits)?;
            let revision =
                document
                    .revision
                    .0
                    .checked_add(1)
                    .ok_or(NumericEditError::RevisionExhausted {
                        file_id: Some(file_id),
                    })?;
            candidates.push(NumericDocumentCandidate {
                file_id,
                save,
                record_index,
                revision: DocumentRevision(revision),
            });
        }
        if !candidates.is_empty() && self.session_revision.checked_add(1).is_none() {
            return Err(NumericEditError::RevisionExhausted { file_id: None });
        }

        Ok(PreparedNumericEdits {
            workspace_id: self.workspace_id,
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            session_revision: self.session_revision,
            document_revisions: self.numeric_document_revisions(),
            targets: edits.iter().map(|edit| edit.target).collect(),
            candidates,
        })
    }

    /// Publish every validated candidate together while its complete boundary still matches.
    ///
    /// The consumed preparation cannot be reused. All fallible checks finish before
    /// any document is changed; actual changes advance each file and the application
    /// exactly once. An empty or unchanged batch advances neither.
    ///
    /// # Errors
    ///
    /// Rejects changed identities, document sets, content generations, revisions,
    /// editable capabilities, or field availability. No part of a stale batch is
    /// published. Revision exhaustion also fails before any publication.
    pub fn publish_numeric_edits(
        &mut self,
        prepared: PreparedNumericEdits,
    ) -> Result<NumericBatchOutcome, NumericEditError> {
        self.validate_numeric_identity(
            prepared.workspace_id,
            prepared.session_id,
            prepared.folder_generation,
        )?;
        if prepared.session_revision != self.session_revision {
            return Err(NumericEditError::StaleSessionRevision {
                expected: prepared.session_revision,
                actual: self.session_revision,
            });
        }
        let current_revisions = self.numeric_document_revisions();
        if current_revisions
            .keys()
            .ne(prepared.document_revisions.keys())
        {
            return Err(NumericEditError::DocumentSetChanged);
        }
        for (file_id, (generation, revision)) in &prepared.document_revisions {
            let document = self
                .document(*file_id)
                .ok_or(NumericEditError::MissingDocument { file_id: *file_id })?;
            validate_document_generation(document, *generation)?;
            if document.revision != *revision {
                return Err(NumericEditError::StaleDocumentRevision {
                    file_id: *file_id,
                    expected: *revision,
                    actual: document.revision,
                });
            }
        }
        for target in &prepared.targets {
            self.read_numeric(target)?;
        }

        let mut positions = Vec::with_capacity(prepared.candidates.len());
        let mut changed_files = Vec::with_capacity(prepared.candidates.len());
        for candidate in &prepared.candidates {
            let position = self
                .documents
                .iter()
                .position(|document| document.entry.file_id == candidate.file_id)
                .ok_or(NumericEditError::MissingDocument {
                    file_id: candidate.file_id,
                })?;
            positions.push(position);
            changed_files.push(candidate.file_id);
        }
        let session_revision = if changed_files.is_empty() {
            self.session_revision
        } else {
            self.session_revision
                .checked_add(1)
                .ok_or(NumericEditError::RevisionExhausted { file_id: None })?
        };

        // Positions remain valid under this exclusive borrow; publication is infallible.
        for (position, candidate) in positions.into_iter().zip(prepared.candidates) {
            let document = &mut self.documents[position];
            document.parsed_working = Some(candidate.save);
            document.record_index = candidate.record_index;
            document.reconcile_unchanged_records();
            document.revision = candidate.revision;
        }
        self.session_revision = session_revision;
        Ok(NumericBatchOutcome {
            changed_files,
            session_revision,
        })
    }

    fn numeric_document(&self, file_id: FileId) -> Result<&DocumentBuffer, NumericEditError> {
        let document = self
            .document(file_id)
            .ok_or(NumericEditError::MissingDocument { file_id })?;
        if !document.is_domain_editable() {
            return Err(NumericEditError::ReadOnly { file_id });
        }
        Ok(document)
    }

    fn validate_numeric_identity(
        &self,
        workspace_id: WorkspaceId,
        session_id: SessionId,
        folder_generation: FolderGeneration,
    ) -> Result<(), NumericEditError> {
        if workspace_id != self.workspace_id {
            return Err(NumericEditError::WorkspaceChanged {
                expected: workspace_id,
                actual: self.workspace_id,
            });
        }
        if session_id != self.session_id {
            return Err(NumericEditError::SessionChanged {
                expected: session_id,
                actual: self.session_id,
            });
        }
        if folder_generation != self.folder_generation {
            return Err(NumericEditError::FolderGenerationChanged {
                expected: folder_generation,
                actual: self.folder_generation,
            });
        }
        Ok(())
    }

    fn numeric_document_revisions(
        &self,
    ) -> BTreeMap<FileId, (DocumentGeneration, DocumentRevision)> {
        self.documents
            .iter()
            .map(|document| {
                (
                    document.entry.file_id,
                    (document.entry.document_generation, document.revision),
                )
            })
            .collect()
    }
}

fn validate_document_generation(
    document: &DocumentBuffer,
    expected: DocumentGeneration,
) -> Result<(), NumericEditError> {
    let actual = document.entry.document_generation;
    if expected != actual {
        return Err(NumericEditError::DocumentGenerationChanged {
            file_id: document.entry.file_id,
            expected,
            actual,
        });
    }
    Ok(())
}

fn numeric_value(
    save: &SaveFile,
    record_index: &RecordIndex,
    target: &FieldTarget,
) -> Result<i64, NumericEditError> {
    match target.field {
        NumericField::Gold | NumericField::Renown | NumericField::Karma => {
            let economy = save
                .economy()
                .map_err(|source| invalid_document(target.file_id, source))?
                .ok_or(NumericEditError::UnavailableField { target: *target })?;
            Ok(match target.field {
                NumericField::Gold => i64::from(economy.gold),
                NumericField::Renown => i64::from(economy.renown),
                _ => i64::from(economy.karma_shards),
            })
        }
        NumericField::Difficulty | NumericField::Mode | NumericField::Playthrough => {
            let settings = save
                .settings()
                .ok_or(NumericEditError::UnavailableField { target: *target })?;
            Ok(match target.field {
                NumericField::Difficulty => i64::from(settings.difficulty),
                NumericField::Mode => i64::from(settings.mode),
                _ => i64::from(settings.playthrough),
            })
        }
        NumericField::ConvoyQuantity(slot_idx) => {
            let convoy = save
                .convoy()
                .map_err(|source| invalid_document(target.file_id, source))?
                .ok_or(NumericEditError::UnavailableField { target: *target })?;
            let slot = convoy
                .slots
                .get(slot_idx)
                .filter(|slot| !slot.is_empty())
                .ok_or(NumericEditError::UnavailableField { target: *target })?;
            Ok(i64::from(slot.qty))
        }
        NumericField::UnitLevel
        | NumericField::UnitExp
        | NumericField::UnitHpCurrent
        | NumericField::UnitStat(_)
        | NumericField::UnitMastery(_) => {
            let unit = numeric_unit(save, record_index, target)?;
            Ok(match target.field {
                NumericField::UnitLevel => i64::from(unit.level),
                NumericField::UnitExp => i64::from(unit.exp),
                NumericField::UnitHpCurrent => i64::from(unit.hp),
                NumericField::UnitStat(stat) => i64::from(unit.stats.to_array()[stat.index()]),
                NumericField::UnitMastery(index) => i64::from(
                    unit.masteries
                        .get(index)
                        .ok_or(NumericEditError::UnavailableField { target: *target })?
                        .exp,
                ),
                _ => unreachable!("unit fields were matched above"),
            })
        }
    }
}

fn numeric_unit(
    save: &SaveFile,
    record_index: &RecordIndex,
    target: &FieldTarget,
) -> Result<UnitAggregate, NumericEditError> {
    let record_id = target
        .record_id
        .ok_or(NumericEditError::MissingRecordTarget { target: *target })?;
    let index = record_index
        .get_idx(record_id)
        .ok_or(NumericEditError::RecordNotFound { target: *target })?;
    match save.unit_at(index) {
        Ok(unit) => Ok(unit),
        Err(SaveError::UnitNotFound(_)) => {
            Err(NumericEditError::RecordNotFound { target: *target })
        }
        Err(source) => Err(invalid_document(target.file_id, source)),
    }
}

fn validate_numeric_range(edit: &NumericEdit) -> Result<(), NumericEditError> {
    let (min, max) = edit.target.field.bounds();
    if !(min..=max).contains(&edit.value) {
        return Err(range_error(edit));
    }
    Ok(())
}

fn range_error(edit: &NumericEdit) -> NumericEditError {
    let (min, max) = edit.target.field.bounds();
    NumericEditError::OutOfRange {
        target: edit.target,
        value: edit.value,
        min,
        max,
    }
}

struct UnitNumericIntent {
    level: u8,
    exp: u8,
    hp: u8,
    stats: UnitStats,
    masteries: BTreeMap<usize, u16>,
    level_exp_changed: bool,
    hp_changed: bool,
    stats_changed: bool,
}

impl UnitNumericIntent {
    fn new(unit: UnitAggregate) -> Self {
        Self {
            level: unit.level,
            exp: unit.exp,
            hp: unit.hp,
            stats: unit.stats,
            masteries: BTreeMap::new(),
            level_exp_changed: false,
            hp_changed: false,
            stats_changed: false,
        }
    }
}

fn numeric_intents(
    save: &SaveFile,
    record_index: &RecordIndex,
    edits: &[NumericEdit],
) -> Result<Vec<EditIntent>, NumericEditError> {
    let mut intents = Vec::new();
    let mut settings: Option<GameSettings> = None;
    let mut units = BTreeMap::new();
    let mut convoy_quantities = BTreeMap::new();
    for edit in edits {
        if edit.value == edit.expected_value {
            continue;
        }
        let file_id = edit.target.file_id;
        match edit.target.field {
            NumericField::Gold => intents.push(EditIntent::SetGold {
                file_id,
                gold: u32::try_from(edit.value).map_err(|_| range_error(edit))?,
            }),
            NumericField::Renown => intents.push(EditIntent::SetRenown {
                file_id,
                renown: u32::try_from(edit.value).map_err(|_| range_error(edit))?,
            }),
            NumericField::Karma => intents.push(EditIntent::SetKarma {
                file_id,
                karma: u32::try_from(edit.value).map_err(|_| range_error(edit))?,
            }),
            NumericField::Difficulty | NumericField::Mode | NumericField::Playthrough => {
                let value = u8::try_from(edit.value).map_err(|_| range_error(edit))?;
                if settings.is_none() {
                    settings = Some(save.settings().ok_or(NumericEditError::UnavailableField {
                        target: edit.target,
                    })?);
                }
                let current = settings
                    .as_mut()
                    .ok_or(NumericEditError::UnavailableField {
                        target: edit.target,
                    })?;
                match edit.target.field {
                    NumericField::Difficulty => current.difficulty = value,
                    NumericField::Mode => current.mode = value,
                    NumericField::Playthrough => current.playthrough = value,
                    _ => unreachable!("campaign fields were matched above"),
                }
            }
            NumericField::ConvoyQuantity(slot_idx) => {
                convoy_quantities.insert(
                    slot_idx,
                    u16::try_from(edit.value).map_err(|_| range_error(edit))?,
                );
            }
            NumericField::UnitLevel
            | NumericField::UnitExp
            | NumericField::UnitHpCurrent
            | NumericField::UnitStat(_)
            | NumericField::UnitMastery(_) => {
                let record_id =
                    edit.target
                        .record_id
                        .ok_or(NumericEditError::MissingRecordTarget {
                            target: edit.target,
                        })?;
                let unit = match units.entry(record_id) {
                    std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                        UnitNumericIntent::new(numeric_unit(save, record_index, &edit.target)?),
                    ),
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                };
                match edit.target.field {
                    NumericField::UnitLevel => {
                        unit.level = u8::try_from(edit.value).map_err(|_| range_error(edit))?;
                        unit.level_exp_changed = true;
                    }
                    NumericField::UnitExp => {
                        unit.exp = u8::try_from(edit.value).map_err(|_| range_error(edit))?;
                        unit.level_exp_changed = true;
                    }
                    NumericField::UnitHpCurrent => {
                        unit.hp = u8::try_from(edit.value).map_err(|_| range_error(edit))?;
                        unit.hp_changed = true;
                    }
                    NumericField::UnitStat(stat) => {
                        let mut stats = unit.stats.to_array();
                        stats[stat.index()] =
                            i16::try_from(edit.value).map_err(|_| range_error(edit))?;
                        unit.stats = UnitStats::from_slice(&stats);
                        unit.stats_changed = true;
                    }
                    NumericField::UnitMastery(index) => {
                        unit.masteries.insert(
                            index,
                            u16::try_from(edit.value).map_err(|_| range_error(edit))?,
                        );
                    }
                    _ => unreachable!("unit fields were matched above"),
                }
            }
        }
    }
    let Some(first) = edits.first() else {
        return Ok(intents);
    };
    let file_id = first.target.file_id;
    if let Some(settings) = settings {
        intents.push(EditIntent::SetGameSettings { file_id, settings });
    }
    if !convoy_quantities.is_empty() {
        intents.push(EditIntent::SetConvoySlotQuantities {
            file_id,
            quantities: convoy_quantities,
        });
    }
    for (record_id, unit) in units {
        if unit.level_exp_changed {
            intents.push(EditIntent::SetUnitLevelExp {
                file_id,
                record_id,
                level: unit.level,
                exp: unit.exp,
            });
        }
        if unit.hp_changed {
            intents.push(EditIntent::SetUnitHp {
                file_id,
                record_id,
                current_hp: unit.hp,
            });
        }
        if unit.stats_changed {
            intents.push(EditIntent::SetUnitStats {
                file_id,
                record_id,
                stats: unit.stats,
            });
        }
        for (entry_idx, exp) in unit.masteries {
            intents.push(EditIntent::SetUnitMastery {
                file_id,
                record_id,
                entry_idx,
                exp,
            });
        }
    }
    Ok(intents)
}

fn validate_numeric_candidate(
    save: &SaveFile,
    record_index: &RecordIndex,
    edits: &[NumericEdit],
) -> Result<(), NumericEditError> {
    let Some(first) = edits.first() else {
        return Ok(());
    };
    let file_id = first.target.file_id;
    // Level three exercises the actual codec without final-save compression cost.
    let bytes = save
        .to_bytes(3)
        .map_err(|source| invalid_document(file_id, source))?;
    let roundtrip =
        SaveFile::from_bytes(bytes, None).map_err(|source| invalid_document(file_id, source))?;
    if !roundtrip.container().header_ok()
        || !roundtrip.container().payload_ok()
        || roundtrip
            .units()
            .map_err(|source| invalid_document(file_id, source))?
            .len()
            != record_index.len()
    {
        return Err(invalid_document(
            file_id,
            SaveError::Corrupted("numeric candidate failed codec read-back".to_string()),
        ));
    }
    for edit in edits {
        let actual = numeric_value(&roundtrip, record_index, &edit.target)?;
        if actual != edit.value {
            return Err(NumericEditError::ReadBackMismatch {
                target: edit.target,
                expected: edit.value,
                actual,
            });
        }
    }
    Ok(())
}

fn invalid_document(file_id: FileId, source: SaveError) -> NumericEditError {
    NumericEditError::InvalidDocument { file_id, source }
}
