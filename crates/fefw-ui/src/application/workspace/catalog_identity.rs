//! Catalog identity and skill-list preconditions for application edits.

use std::collections::{HashMap, HashSet};

use fefw_core::domain::UnitAggregate;
use fefw_core::{Result, SaveError};

use super::{EditIntent, OpaqueRecordId, WorkspaceApplication};

const EQUIPPED_SKILL_CAPACITY: usize = 5;
const SHARED_LEARNED_LIST: usize = 5;

/// Immutable identity sets supplied by the application's catalog composition root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogIdentityPolicy {
    items: HashSet<u32>,
    skills: HashSet<u32>,
}

impl CatalogIdentityPolicy {
    /// Builds the identity policy from source-backed catalog definitions.
    pub fn new(
        items: impl IntoIterator<Item = u32>,
        skills: impl IntoIterator<Item = u32>,
    ) -> Self {
        Self {
            items: items.into_iter().collect(),
            skills: skills.into_iter().collect(),
        }
    }

    /// Rejects unverified identities and unsupported skill-list writes without changing the application.
    ///
    /// # Errors
    ///
    /// Returns target, catalog identity, skill-list role or observed category errors.
    pub fn validate(&self, application: &WorkspaceApplication, intent: &EditIntent) -> Result<()> {
        match intent {
            EditIntent::AddUnitItem { item_id, .. } => self.require_item(*item_id)?,
            EditIntent::ReplaceUnitItem {
                record_id,
                entry_idx,
                item_id,
                ..
            } => {
                let unit = unit_for(application, intent, *record_id)?;
                if unit.items.get(*entry_idx).map(|item| item.id) != Some(*item_id) {
                    self.require_item(*item_id)?;
                }
            }
            EditIntent::AddUnitSkill {
                record_id,
                list_idx,
                skill_id,
                ..
            } => {
                require_learned_list(*list_idx, "add")?;
                let unit = unit_for(application, intent, *record_id)?;
                skill_list(&unit, *list_idx)?;
                self.require_skill(*skill_id)?;
            }
            EditIntent::SetUnitSkill {
                record_id,
                list_idx,
                entry_idx,
                skill_id,
                ..
            } => {
                let unit = unit_for(application, intent, *record_id)?;
                if !matches!(list_idx, 0 | 1) {
                    return Err(SaveError::Corrupted(format!(
                        "skill list {list_idx} does not allow replacement"
                    )));
                }
                let list = skill_list(&unit, *list_idx)?;
                if list.len() > EQUIPPED_SKILL_CAPACITY {
                    return Err(SaveError::Corrupted(format!(
                        "equipped skill list {list_idx} exceeds capacity {EQUIPPED_SKILL_CAPACITY}"
                    )));
                }
                let current = list
                    .get(*entry_idx)
                    .ok_or_else(|| missing_skill_entry(*list_idx, *entry_idx))?;
                if current != skill_id {
                    self.require_skill(*skill_id)?;
                    require_equipped_role(application, intent, *list_idx, *skill_id)?;
                }
            }
            EditIntent::RemoveUnitSkill {
                record_id,
                list_idx,
                entry_idx,
                ..
            } => {
                require_learned_list(*list_idx, "remove")?;
                let unit = unit_for(application, intent, *record_id)?;
                let skill_id = skill_list(&unit, *list_idx)?
                    .get(*entry_idx)
                    .ok_or_else(|| missing_skill_entry(*list_idx, *entry_idx))?;
                if unit
                    .skill_lists
                    .iter()
                    .take(2)
                    .any(|list| list.contains(skill_id))
                {
                    return Err(SaveError::Corrupted(format!(
                        "learned skill 0x{skill_id:08X} is still equipped; removal requires a linked plan"
                    )));
                }
            }
            EditIntent::ReplaceConvoySlot {
                slot_idx,
                item_id,
                qty,
                ..
            } => {
                self.validate_convoy(application, intent, [(*slot_idx, (*item_id, *qty))])?;
            }
            EditIntent::ReplaceConvoySlots { updates, .. } => {
                self.validate_convoy(
                    application,
                    intent,
                    updates.iter().map(|(slot, value)| (*slot, *value)),
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    fn require_item(&self, hash: u32) -> Result<()> {
        if self.items.contains(&hash) {
            Ok(())
        } else {
            Err(SaveError::Corrupted(format!(
                "item 0x{hash:08X} has no verified catalog entity definition"
            )))
        }
    }

    fn require_skill(&self, hash: u32) -> Result<()> {
        if self.skills.contains(&hash) {
            Ok(())
        } else {
            Err(SaveError::Corrupted(format!(
                "skill 0x{hash:08X} has no verified catalog entity definition"
            )))
        }
    }

    fn validate_convoy(
        &self,
        application: &WorkspaceApplication,
        intent: &EditIntent,
        updates: impl IntoIterator<Item = (usize, (u32, u16))>,
    ) -> Result<()> {
        let document = application.document(intent.file_id()).ok_or_else(|| {
            SaveError::Corrupted("catalog identity target document is missing".to_owned())
        })?;
        let convoy = document
            .save_for_edit()?
            .convoy()?
            .ok_or_else(|| SaveError::BlockNotFound("Transporter".to_owned()))?;
        let mut changes: HashMap<u32, i64> = HashMap::new();
        let mut slots = HashSet::new();
        for (slot_index, (item_id, quantity)) in updates {
            if !slots.insert(slot_index) {
                return Err(SaveError::Corrupted(
                    "catalog identity validation received duplicate slot updates".to_owned(),
                ));
            }
            if let Some(existing) = convoy
                .slots
                .get(slot_index)
                .filter(|slot| !slot.is_empty())
                .and_then(|slot| slot.item.as_ref())
            {
                *changes.entry(existing.id).or_default() -= 1;
            }
            if item_id != 0 && quantity != 0 {
                *changes.entry(item_id).or_default() += 1;
            }
        }
        for (item_id, change) in changes {
            if change > 0 {
                self.require_item(item_id)?;
            }
        }
        Ok(())
    }
}

fn require_learned_list(list_index: usize, action: &str) -> Result<()> {
    if list_index == SHARED_LEARNED_LIST {
        Ok(())
    } else {
        Err(SaveError::Corrupted(format!(
            "skill list {list_index} does not allow {action}; only shared learned list {SHARED_LEARNED_LIST} may change length"
        )))
    }
}

fn skill_list(unit: &UnitAggregate, list_index: usize) -> Result<&[u32]> {
    unit.skill_lists
        .get(list_index)
        .map(Vec::as_slice)
        .ok_or_else(|| {
            SaveError::Corrupted(format!(
                "skill list {list_index} does not exist on the target record"
            ))
        })
}

fn missing_skill_entry(list_index: usize, entry_index: usize) -> SaveError {
    SaveError::Corrupted(format!(
        "skill entry {entry_index} of list {list_index} does not exist on the target record"
    ))
}

fn require_equipped_role(
    application: &WorkspaceApplication,
    intent: &EditIntent,
    destination: usize,
    skill_id: u32,
) -> Result<()> {
    let document = application.document(intent.file_id()).ok_or_else(|| {
        SaveError::Corrupted("catalog identity target document is missing".to_owned())
    })?;
    let mut roles = [false; 2];
    for unit in document.save_for_edit()?.units()? {
        for (index, list) in unit.skill_lists.iter().take(2).enumerate() {
            if list.contains(&skill_id) {
                roles[index] = true;
            }
        }
    }
    if roles[destination] && !roles[1 - destination] {
        Ok(())
    } else {
        Err(SaveError::Corrupted(format!(
            "skill 0x{skill_id:08X} has no unambiguous equipped-role evidence for list {destination}"
        )))
    }
}

fn unit_for(
    application: &WorkspaceApplication,
    intent: &EditIntent,
    record_id: OpaqueRecordId,
) -> Result<UnitAggregate> {
    let document = application.document(intent.file_id()).ok_or_else(|| {
        SaveError::Corrupted("catalog identity target document is missing".to_owned())
    })?;
    let index = document.record_index.get_idx(record_id).ok_or_else(|| {
        SaveError::Corrupted("catalog identity target record is missing".to_owned())
    })?;
    document.save_for_edit()?.unit_at(index)
}
