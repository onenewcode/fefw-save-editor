//! Normalized pending changes and scoped discard definitions.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::application::workspace::{
    DocumentBuffer, DocumentGeneration, DocumentRevision, FieldId, FileId, FolderGeneration,
    OpaqueRecordId, PathKey, SessionId, WorkspaceApplication,
};
use fefw_core::domain::unit::UnitAggregate;
use fefw_core::error::{Result, SaveError};

/// A normalized granular difference between accepted baseline and current working state.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PendingDiff {
    pub file_id: FileId,
    pub path_key: PathKey,
    pub field_id: FieldId,
    pub record_id: Option<OpaqueRecordId>,
    pub category: String,
    pub entity_name: String,
    pub field_name: String,
    pub baseline_display: String,
    pub current_display: String,
}

/// Collection of all pending changes across all files in the workspace.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct PendingChangeSet {
    pub diffs: Vec<PendingDiff>,
}

impl PendingChangeSet {
    pub fn new() -> Self {
        Self { diffs: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.diffs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.diffs.len()
    }

    /// Number of distinct files that have pending changes.
    pub fn affected_file_count(&self) -> usize {
        let set: HashSet<FileId> = self.diffs.iter().map(|d| d.file_id).collect();
        set.len()
    }

    /// Check if a specific file has pending changes.
    pub fn has_file_changes(&self, file_id: FileId) -> bool {
        self.diffs.iter().any(|d| d.file_id == file_id)
    }

    /// Compute pending change set across all document buffers.
    pub fn compute_from_buffers(buffers: &[DocumentBuffer]) -> Self {
        let mut diffs = Vec::new();
        for doc in buffers.iter().filter(|doc| doc.has_changes()) {
            let mut document_diffs = compare_document(doc).unwrap_or_default();
            if document_diffs.is_empty() {
                document_diffs.push(PendingDiff {
                    file_id: doc.entry.file_id,
                    path_key: doc.entry.path_key.clone(),
                    field_id: FieldId::new("document.content"),
                    record_id: None,
                    category: "File".to_string(),
                    entity_name: doc.entry.display_path.clone(),
                    field_name: "File content (all changes)".to_string(),
                    baseline_display: "Accepted file content".to_string(),
                    current_display: "Modified file content".to_string(),
                });
            }
            diffs.extend(document_diffs);
        }
        Self { diffs }
    }
}

/// Specific, explicit scope for discarding pending changes.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum DiscardScope {
    Field {
        file_id: FileId,
        field_id: FieldId,
        record_id: Option<OpaqueRecordId>,
    },
    Record {
        file_id: FileId,
        record_id: OpaqueRecordId,
    },
    Document {
        file_id: FileId,
    },
    Workspace,
}

/// Preview of pending changes that would be removed by a discard scope.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DiscardPreview {
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub session_revision: u64,
    pub document_revisions: Vec<(FileId, DocumentGeneration, DocumentRevision)>,
    pub scope: DiscardScope,
    pub discarded_diffs: Vec<PendingDiff>,
    pub remaining_diff_count: usize,
}

impl WorkspaceApplication {
    /// Compute the current pending change set across all documents.
    #[must_use]
    pub fn compute_pending_changes(&self) -> PendingChangeSet {
        PendingChangeSet::compute_from_buffers(&self.documents)
    }

    /// Returns whether any working document differs from its accepted baseline.
    #[must_use]
    pub fn has_pending_changes(&self) -> bool {
        self.documents.iter().any(DocumentBuffer::has_changes)
    }

    /// Preview what one discard scope would restore.
    #[must_use]
    pub fn preview_discard(&self, scope: DiscardScope) -> DiscardPreview {
        let current_changes = self.compute_pending_changes();
        let mut discarded = Vec::new();
        for diff in &current_changes.diffs {
            let matches = match &scope {
                DiscardScope::Workspace => true,
                DiscardScope::Document { file_id } => diff.file_id == *file_id,
                DiscardScope::Record { file_id, record_id } => {
                    diff.file_id == *file_id && diff.record_id == Some(*record_id)
                }
                DiscardScope::Field {
                    file_id,
                    field_id,
                    record_id,
                } => {
                    diff.file_id == *file_id
                        && (diff.field_id == *field_id || field_id.as_str() == "unit.record")
                        && diff.record_id == *record_id
                }
            };
            if matches {
                discarded.push(diff.clone());
            }
        }

        DiscardPreview {
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            session_revision: self.session_revision,
            document_revisions: self
                .documents
                .iter()
                .map(|document| {
                    (
                        document.entry.file_id,
                        document.entry.document_generation,
                        document.revision,
                    )
                })
                .collect(),
            remaining_diff_count: current_changes.len().saturating_sub(discarded.len()),
            scope,
            discarded_diffs: discarded,
        }
    }

    /// Apply a confirmed scope only while its preview still describes the current state.
    ///
    /// # Errors
    ///
    /// Rejects stale previews, missing targets, or invalid candidate reconstructions.
    /// No working document or revision changes unless every candidate validates.
    pub fn apply_discard(
        &mut self,
        preview: &DiscardPreview,
    ) -> std::result::Result<PendingChangeSet, SaveError> {
        if preview.session_revision != self.session_revision
            || *preview != self.preview_discard(preview.scope.clone())
        {
            return Err(SaveError::Corrupted("discard preview is stale".to_string()));
        }
        super::discard::validate_scope(self, &preview.scope)?;
        if preview.discarded_diffs.is_empty() {
            return Ok(self.compute_pending_changes());
        }
        let mut candidates = Vec::new();
        for (index, document) in self.documents.iter().enumerate() {
            if !preview
                .discarded_diffs
                .iter()
                .any(|diff| diff.file_id == document.entry.file_id)
            {
                continue;
            }
            let mut candidate = document.clone();
            super::discard::restore_scope(&mut candidate, &preview.scope)?;
            super::discard::validate_candidate(&candidate)?;
            candidate.reconcile_unchanged_records();
            candidate.revision = document.revision.next();
            candidates.push((index, candidate));
        }
        for (index, candidate) in candidates {
            self.documents[index] = candidate;
        }
        self.session_revision += 1;
        Ok(self.compute_pending_changes())
    }

    /// Discard one scope without retaining a preview for later confirmation.
    ///
    /// # Errors
    ///
    /// Returns candidate reconstruction or codec validation failures.
    pub fn discard_pending(
        &mut self,
        scope: DiscardScope,
    ) -> std::result::Result<PendingChangeSet, SaveError> {
        let preview = self.preview_discard(scope);
        self.apply_discard(&preview)
    }
}

/// Stable stat keys are independent of UI language and array position in a rendered row.
pub(super) const STAT_FIELDS: [(&str, &str); 9] = [
    ("hp_gained", "HP gained"),
    ("str", "Strength"),
    ("mag", "Magic"),
    ("dex", "Dexterity"),
    ("spd", "Speed"),
    ("lck", "Luck"),
    ("def", "Defense"),
    ("res", "Resistance"),
    ("cha", "Charm"),
];

struct ChangeBuilder<'a> {
    doc: &'a DocumentBuffer,
    diffs: Vec<PendingDiff>,
}

impl ChangeBuilder<'_> {
    fn field(
        &mut self,
        record: Option<OpaqueRecordId>,
        key: &str,
        label: &str,
        before: impl ToString,
        after: impl ToString,
    ) {
        let (before, after) = (before.to_string(), after.to_string());
        if before == after {
            return;
        }
        let category = key.split('.').next().unwrap_or("file");
        self.diffs.push(PendingDiff {
            file_id: self.doc.entry.file_id,
            path_key: self.doc.entry.path_key.clone(),
            field_id: FieldId::new(key),
            record_id: record,
            category: category.to_string(),
            entity_name: record.map_or_else(
                || self.doc.entry.display_path.clone(),
                |id| format!("Unit {id}"),
            ),
            field_name: label.to_string(),
            baseline_display: before,
            current_display: after,
        });
    }

    fn unit(&mut self, id: OpaqueRecordId, before: &UnitAggregate, after: &UnitAggregate) {
        let id = Some(id);
        self.field(
            id,
            "unit.person",
            "Person",
            format!("{:08X}", before.person_id),
            format!("{:08X}", after.person_id),
        );
        self.field(
            id,
            "unit.class",
            "Class",
            format!("{:08X}", before.active_class),
            format!("{:08X}", after.active_class),
        );
        self.field(id, "unit.level", "Level", before.level, after.level);
        self.field(id, "unit.exp", "EXP", before.exp, after.exp);
        self.field(id, "unit.hp.current", "Current HP", before.hp, after.hp);
        for ((key, label), (old, new)) in STAT_FIELDS.iter().zip(
            before
                .stats
                .to_array()
                .into_iter()
                .zip(after.stats.to_array()),
        ) {
            self.field(id, &format!("unit.stats.{key}"), label, old, new);
        }
        if before.masteries.len() == after.masteries.len()
            && before
                .masteries
                .iter()
                .zip(&after.masteries)
                .all(|(a, b)| a.discipline == b.discipline)
        {
            for (index, (old, new)) in before.masteries.iter().zip(&after.masteries).enumerate() {
                self.field(
                    id,
                    &format!("unit.mastery.{index}"),
                    &format!("Mastery {} EXP", index + 1),
                    old.exp,
                    new.exp,
                );
            }
        } else {
            self.field(
                id,
                "unit.record",
                "Unit structure",
                format!("{:?}", before.masteries),
                format!("{:?}", after.masteries),
            );
        }
        self.field(
            id,
            "unit.items",
            "Carried items",
            format!("{:?}", before.items),
            format!("{:?}", after.items),
        );
        self.field(
            id,
            "unit.skills",
            "Skills",
            format!("{:?}", before.skill_lists),
            format!("{:?}", after.skill_lists),
        );
        self.field(
            id,
            "unit.classes",
            "Unlocked classes",
            format!("{:?}", before.classes),
            format!("{:?}", after.classes),
        );
        self.field(id, "unit.flags", "Unit flags", before.flags, after.flags);
        self.field(
            id,
            "unit.progress",
            "Unit progress",
            format!("{:?}", before.progress),
            format!("{:?}", after.progress),
        );
    }
}

fn compare_document(doc: &DocumentBuffer) -> Result<Vec<PendingDiff>> {
    let (Some(base), Some(work)) = (doc.baseline_save(), doc.parsed_working.as_ref()) else {
        return Ok(Vec::new());
    };
    let mut changes = ChangeBuilder {
        doc,
        diffs: Vec::new(),
    };
    if let (Some(old), Some(new)) = (base.economy()?, work.economy()?) {
        changes.field(None, "economy.gold", "Gold", old.gold, new.gold);
        changes.field(None, "economy.renown", "Renown", old.renown, new.renown);
        changes.field(
            None,
            "economy.karma",
            "Karma shards",
            old.karma_shards,
            new.karma_shards,
        );
    }
    if let (Some(old), Some(new)) = (base.settings(), work.settings()) {
        changes.field(
            None,
            "settings.difficulty",
            "Difficulty",
            old.difficulty,
            new.difficulty,
        );
        changes.field(None, "settings.mode", "Game mode", old.mode, new.mode);
        changes.field(
            None,
            "settings.playthrough",
            "Playthrough",
            old.playthrough,
            new.playthrough,
        );
    }
    let (old_units, new_units) = (base.units()?, work.units()?);
    if old_units.len() != doc.baseline_record_index.len()
        || new_units.len() != doc.record_index.len()
    {
        return Err(SaveError::Corrupted(
            "unit identity index does not match the document".to_string(),
        ));
    }
    let all_ids: BTreeSet<_> = doc
        .baseline_record_index
        .ordered_ids()
        .iter()
        .copied()
        .chain(doc.record_index.ordered_ids().iter().copied())
        .collect();
    for id in all_ids {
        let old = doc
            .baseline_record_index
            .get_idx(id)
            .and_then(|i| old_units.get(i));
        let new = doc.record_index.get_idx(id).and_then(|i| new_units.get(i));
        match (old, new) {
            (Some(old), Some(new)) => changes.unit(id, old, new),
            (None, Some(_)) => changes.field(
                Some(id),
                "unit.presence",
                "Added unit and its edits",
                "Absent",
                "Present",
            ),
            (Some(_), None) => changes.field(
                Some(id),
                "unit.presence",
                "Removed unit",
                "Present",
                "Absent",
            ),
            (None, None) => unreachable!("record ID came from one of the two indexes"),
        }
    }
    if let (Some(old), Some(new)) = (base.convoy()?, work.convoy()?) {
        for (index, (old, new)) in old.slots.iter().zip(&new.slots).enumerate() {
            if old.item != new.item {
                // Replacing a slot's object also changes the quantity's target identity.
                changes.field(
                    None,
                    &format!("convoy.slot.{index}.item"),
                    &format!("Slot {} item and quantity", index + 1),
                    format!("{:?} × {}", old.item, old.qty),
                    format!("{:?} × {}", new.item, new.qty),
                );
            } else {
                changes.field(
                    None,
                    &format!("convoy.slot.{index}.qty"),
                    &format!("Slot {} quantity", index + 1),
                    old.qty,
                    new.qty,
                );
            }
        }
    }
    let flag_map = |save: &fefw_core::domain::SaveFile| {
        let mut entries = BTreeMap::new();
        for map in save.flags().maps {
            let mut occurrences = BTreeMap::<u32, usize>::new();
            for flag in map.flags {
                let occurrence = occurrences.entry(flag.hash).or_default();
                entries.insert((map.map_index, flag.hash, *occurrence), flag.value);
                *occurrence += 1;
            }
        }
        entries
    };
    let (old_flags, new_flags) = (flag_map(base), flag_map(work));
    let flag_keys: BTreeSet<_> = old_flags.keys().chain(new_flags.keys()).copied().collect();
    for (map, hash, occurrence) in flag_keys {
        let key = (map, hash, occurrence);
        let display =
            |value: Option<&i32>| value.map_or_else(|| "Absent".to_string(), ToString::to_string);
        changes.field(
            None,
            &format!("flags.{map}.{hash:08X}.{occurrence}"),
            &format!(
                "Flag {hash:08X} (map {}, entry {})",
                map + 1,
                occurrence + 1
            ),
            display(old_flags.get(&key)),
            display(new_flags.get(&key)),
        );
    }
    if let (Some(old), Some(new)) = (
        base.supports(&doc.known_support_hashes),
        work.supports(&doc.known_support_hashes),
    ) {
        let mut hashes: Vec<_> = old.entries.keys().chain(new.entries.keys()).collect();
        hashes.sort();
        hashes.dedup();
        for hash in hashes {
            let before = old.entries.get(hash).map(|entry| entry.points);
            let after = new.entries.get(hash).map(|entry| entry.points);
            if before != after {
                changes.field(
                    None,
                    &format!("support.{hash:08X}"),
                    &format!("Support {hash:08X} points"),
                    before.map_or_else(|| "Absent".to_string(), |points| points.to_string()),
                    after.map_or_else(|| "Absent".to_string(), |points| points.to_string()),
                );
            }
        }
    }
    Ok(changes.diffs)
}
