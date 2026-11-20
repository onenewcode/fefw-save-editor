//! Candidate reconstruction from current values and the accepted baseline, without command replay.

use super::OpaqueRecordId;
use super::WorkspaceApplication;
use super::changes::{DiscardScope, STAT_FIELDS};
use super::document::DocumentBuffer;
use super::editing::{support_matrix, write_support_points};
use fefw_core::domain::SaveFile;
use fefw_core::domain::unit::UnitStats;
use fefw_core::error::{Result, SaveError};

fn invalid_target() -> SaveError {
    SaveError::Corrupted("discard target does not exist in this document generation".to_string())
}

pub(super) fn validate_scope(
    application: &WorkspaceApplication,
    scope: &DiscardScope,
) -> Result<()> {
    let (file_id, record_id) = match scope {
        DiscardScope::Workspace => return Ok(()),
        DiscardScope::Document { file_id } => (*file_id, None),
        DiscardScope::Record { file_id, record_id } => (*file_id, Some(*record_id)),
        DiscardScope::Field {
            file_id, record_id, ..
        } => (*file_id, *record_id),
    };
    let doc = application.document(file_id).ok_or_else(invalid_target)?;
    if let Some(id) = record_id
        && doc.record_index.get_idx(id).is_none()
        && doc.baseline_record_index.get_idx(id).is_none()
    {
        return Err(invalid_target());
    }
    Ok(())
}

pub(super) fn restore_scope(doc: &mut DocumentBuffer, scope: &DiscardScope) -> Result<()> {
    match scope {
        DiscardScope::Workspace | DiscardScope::Document { .. } => doc.reset_to_baseline(),
        DiscardScope::Record { record_id, .. } => restore_record(doc, *record_id)?,
        DiscardScope::Field {
            field_id,
            record_id,
            ..
        } => match field_id.as_str() {
            "document.content" => doc.reset_to_baseline(),
            "unit.presence" | "unit.record" => {
                restore_record(doc, record_id.ok_or_else(invalid_target)?)?
            }
            field if field.starts_with("unit.") => {
                restore_unit_field(doc, record_id.ok_or_else(invalid_target)?, field)?
            }
            field => restore_document_field(doc, field)?,
        },
    }
    Ok(())
}

/// Check the same codecs and structural parser used for saved data before publication.
pub(super) fn validate_candidate(doc: &DocumentBuffer) -> Result<()> {
    if let Some(save) = &doc.parsed_working {
        let roundtrip = SaveFile::from_bytes(save.to_bytes(3)?, None)?;
        if roundtrip.units()?.len() != doc.record_index.len()
            || !roundtrip.container().header_ok()
            || !roundtrip.container().payload_ok()
        {
            return Err(SaveError::Corrupted(
                "discard candidate failed read-back validation".to_string(),
            ));
        }
    }
    Ok(())
}

fn restore_record(doc: &mut DocumentBuffer, id: OpaqueRecordId) -> Result<()> {
    let old_index = doc.baseline_record_index.get_idx(id);
    let new_index = doc.record_index.get_idx(id);
    let base = doc.baseline_save().ok_or_else(invalid_target)?.clone();
    match (old_index, new_index) {
        (Some(old), Some(new)) => {
            let unit = base.unit_at(old)?;
            doc.working_save_mut()?
                .copy_unit_from(&base, &unit, Some(new))?;
        }
        (None, Some(new)) => {
            doc.working_save_mut()?.remove_unit(new)?;
            doc.record_index.on_unit_removed(new);
        }
        (Some(old), None) => {
            // Reinsert before the next surviving baseline record. Preserve every current
            // record's contents and identity, including independently created records. A
            // created record may reuse the identity of the deleted baseline record, so restoring
            // the old one must not silently duplicate a character that is already present again.
            let restored = base.unit_at(old)?;
            let baseline_count = base
                .units()?
                .iter()
                .filter(|unit| unit.person_id == restored.person_id)
                .count();
            let current_count = doc
                .working_save_mut()?
                .units()?
                .iter()
                .filter(|unit| unit.person_id == restored.person_id)
                .count();
            if current_count >= baseline_count {
                return Err(SaveError::DuplicateCharacter(restored.person_id));
            }
            let order = doc.record_index.ordered_ids();
            let baseline_order = doc.baseline_record_index.ordered_ids();
            let position = baseline_order
                .iter()
                .skip(old + 1)
                .find_map(|next| order.iter().position(|current| current == next))
                .or_else(|| {
                    baseline_order[..old].iter().rev().find_map(|previous| {
                        order
                            .iter()
                            .position(|current| current == previous)
                            .map(|i| i + 1)
                    })
                })
                .unwrap_or(0);
            doc.working_save_mut()?
                .insert_unit_from(&base, old, position)?;
            doc.record_index.on_unit_added(position, id);
        }
        (None, None) => return Err(invalid_target()),
    }
    Ok(())
}

fn restore_unit_field(doc: &mut DocumentBuffer, id: OpaqueRecordId, field: &str) -> Result<()> {
    let base_index = doc
        .baseline_record_index
        .get_idx(id)
        .ok_or_else(invalid_target)?;
    let current_index = doc.record_index.get_idx(id).ok_or_else(invalid_target)?;
    let base = doc
        .baseline_save()
        .ok_or_else(invalid_target)?
        .unit_at(base_index)?;
    let save = doc.working_save_mut()?;
    let current = save.unit_at(current_index)?;
    match field {
        "unit.person" => {
            current.write_person_id_in_place(&mut save.container_mut().payload, base.person_id)
        }
        "unit.class" => current
            .write_active_class_in_place(&mut save.container_mut().payload, base.active_class),
        "unit.level" => current.write_level_exp_in_place(
            &mut save.container_mut().payload,
            base.level,
            current.exp,
        ),
        "unit.exp" => current.write_level_exp_in_place(
            &mut save.container_mut().payload,
            current.level,
            base.exp,
        ),
        "unit.hp.current" => {
            current.write_current_hp_in_place(&mut save.container_mut().payload, base.hp)
        }
        "unit.flags" => fefw_core::infra::endian::write_u16_le(
            &mut save.container_mut().payload[current.start + 8..current.start + 10],
            base.flags,
        ),
        "unit.progress" => save.container_mut().payload[current.start + 26..current.start + 35]
            .copy_from_slice(&base.progress),
        key if key.starts_with("unit.stats.") => {
            let stat = &key["unit.stats.".len()..];
            let index = STAT_FIELDS
                .iter()
                .position(|(key, _)| *key == stat)
                .ok_or_else(invalid_target)?;
            let mut values = current.stats.to_array();
            values[index] = base.stats.to_array()[index];
            current.write_stats_in_place(
                &mut save.container_mut().payload,
                UnitStats::from_slice(&values),
            );
        }
        key if key.starts_with("unit.mastery.") => {
            let index = key["unit.mastery.".len()..]
                .parse::<usize>()
                .map_err(|_| invalid_target())?;
            let old = base.masteries.get(index).ok_or_else(invalid_target)?;
            let new = current.masteries.get(index).ok_or_else(invalid_target)?;
            if old.discipline != new.discipline {
                return Err(invalid_target());
            }
            current.write_mastery_exp_in_place(&mut save.container_mut().payload, index, old.exp);
        }
        _ => {
            return Err(SaveError::Corrupted(format!(
                "field {field} requires a supported field reconstruction"
            )));
        }
    }
    Ok(())
}

fn restore_document_field(doc: &mut DocumentBuffer, field: &str) -> Result<()> {
    let base = doc.baseline_save().ok_or_else(invalid_target)?.clone();
    let hashes = doc.known_support_hashes.clone();
    let save = doc.working_save_mut()?;
    match field {
        "economy.gold" => {
            save.set_gold(base.economy()?.ok_or_else(invalid_target)?.gold)?;
        }
        "economy.renown" | "economy.karma" => {
            let old = base.economy()?.ok_or_else(invalid_target)?;
            let new = save.economy()?.ok_or_else(invalid_target)?;
            save.set_currencies(
                if field == "economy.renown" {
                    old.renown
                } else {
                    new.renown
                },
                if field == "economy.karma" {
                    old.karma_shards
                } else {
                    new.karma_shards
                },
            )?;
        }
        key if key.starts_with("settings.") => {
            let old = base.settings().ok_or_else(invalid_target)?;
            let mut new = save.settings().ok_or_else(invalid_target)?;
            match key {
                "settings.difficulty" => new.difficulty = old.difficulty,
                "settings.mode" => new.mode = old.mode,
                "settings.playthrough" => new.playthrough = old.playthrough,
                _ => return Err(invalid_target()),
            }
            save.set_settings(new)?;
        }
        key if key.starts_with("convoy.slot.") => {
            let parts: Vec<_> = key.split('.').collect();
            if parts.len() != 4 {
                return Err(invalid_target());
            }
            let index = parts[2].parse::<usize>().map_err(|_| invalid_target())?;
            let old = base.convoy()?.ok_or_else(invalid_target)?;
            let mut new = save.convoy()?.ok_or_else(invalid_target)?;
            let baseline = old.slots.get(index).ok_or_else(invalid_target)?;
            let slot = new.slots.get_mut(index).ok_or_else(invalid_target)?;
            match parts[3] {
                "qty" if slot.item == baseline.item => slot.qty = baseline.qty,
                "item" => *slot = baseline.clone(),
                _ => return Err(invalid_target()),
            }
            save.replace_convoy(&new.slots)?;
        }
        key if key.starts_with("flags.") => {
            let parts: Vec<_> = key.split('.').collect();
            if parts.len() != 4 {
                return Err(invalid_target());
            }
            let map_index = parts[1].parse::<usize>().map_err(|_| invalid_target())?;
            let hash = u32::from_str_radix(parts[2], 16).map_err(|_| invalid_target())?;
            let occurrence = parts[3].parse::<usize>().map_err(|_| invalid_target())?;
            let old = base.flags();
            let baseline = old.maps.get(map_index).and_then(|map| {
                map.flags
                    .iter()
                    .filter(|flag| flag.hash == hash)
                    .nth(occurrence)
            });
            let mut new = save.flags();
            let map = new.maps.get_mut(map_index).ok_or_else(invalid_target)?;
            let position = map
                .flags
                .iter()
                .enumerate()
                .filter(|(_, flag)| flag.hash == hash)
                .nth(occurrence)
                .map(|(i, _)| i);
            match (position, baseline) {
                (Some(index), Some(old)) => {
                    map.flags[index].value = old.value;
                    map.flags[index].is_wide = old.is_wide;
                }
                (Some(index), None) => {
                    map.flags.remove(index);
                }
                (None, Some(old)) => map.flags.push(old.clone()),
                (None, None) => return Err(invalid_target()),
            }
            save.rewrite_flag_map(map)?;
        }
        key if key.starts_with("support.") => {
            let hash =
                u32::from_str_radix(&key["support.".len()..], 16).map_err(|_| invalid_target())?;
            let matrix = base.supports(&hashes).ok_or_else(invalid_target)?;
            let points = matrix.entries.get(&hash).ok_or_else(invalid_target)?.points;
            let mut current = support_matrix(save, &hashes)?;
            write_support_points(save, &mut current, hash, points)?;
        }
        _ => return Err(invalid_target()),
    }
    Ok(())
}
