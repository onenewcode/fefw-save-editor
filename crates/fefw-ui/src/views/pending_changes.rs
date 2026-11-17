//! Pending changes review and scoped discard view.

use nsh_core::prelude::*;

use fefw_core::app::workspace::FileId;
use fefw_core::app::workspace::changes::{DiscardScope, PendingDiff};
use fefw_core::app::workspace::identity::OpaqueRecordId;

use crate::state::{ActiveView, AppState};
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

/// Localized field name for a draft row, falling back to the stable field id.
fn draft_field_label(state: &AppState, field_id: &str) -> String {
    const STAT_KEYS: [&str; 9] = [
        "stats.hp",
        "stats.str",
        "stats.mag",
        "stats.dex",
        "stats.spd",
        "stats.lck",
        "stats.def",
        "stats.res",
        "stats.cha",
    ];
    const MASTERY_KEYS: [&str; 13] = [
        "masteries.swords",
        "masteries.lances",
        "masteries.axes",
        "masteries.bows",
        "masteries.brawling",
        "masteries.reason",
        "masteries.faith",
        "masteries.authority",
        "masteries.armor",
        "masteries.riding",
        "masteries.flying",
        "masteries.infantry",
        "masteries.tactics",
    ];
    if let Some(index) = field_id.strip_prefix("unit.stat.")
        && let Ok(index) = index.parse::<usize>()
        && let Some(key) = STAT_KEYS.get(index)
    {
        return state.t(key);
    }
    if let Some(index) = field_id.strip_prefix("unit.mastery.")
        && let Ok(index) = index.parse::<usize>()
        && let Some(key) = MASTERY_KEYS.get(index)
    {
        return state.t(key);
    }
    if field_id.starts_with("support.points.") {
        return state.t("supports.col_points");
    }
    if let Some(rest) = field_id.strip_prefix("convoy.")
        && rest.starts_with("slot.")
    {
        return state.t("convoy.col_qty");
    }
    if let Some(name) = field_id.strip_prefix("settings.") {
        return match name {
            "difficulty" => state.t("economy.difficulty"),
            "mode" => state.t("economy.mode"),
            "playthrough" => state.t("economy.playthrough"),
            _ => field_id.to_string(),
        };
    }
    match field_id {
        "economy.gold" => state.t("economy.gold"),
        "economy.renown" => state.t("economy.renown"),
        "economy.karma" => state.t("economy.karma"),
        "unit.level" => state.t("units.level"),
        "unit.exp" => state.t("units.mastery_exp"),
        "unit.hp" => state.t("stats.hp"),
        "unit.max_hp" => state.t("units.label_max"),
        _ => field_id.to_string(),
    }
}

/// Identity for a draft row: unit roster location or support bond title.
fn draft_location(
    state: &AppState,
    field_id: &str,
    record_id: Option<OpaqueRecordId>,
) -> Option<String> {
    if let Some(hash) = field_id.strip_prefix("support.points.")
        && let Ok(hash) = u32::from_str_radix(hash, 16)
        && let Some(title) = crate::views::supports::support_pair_title(state, hash)
    {
        return Some(format!("{} · {title}", state.t("supports.title")));
    }
    if let Some(rest) = field_id.strip_prefix("convoy.")
        && let Some(rest) = rest.strip_prefix("slot.")
        && let Some(index) = rest.strip_suffix(".qty")
        && let Ok(index) = index.parse::<usize>()
        && let Some(name) = crate::views::convoy::convoy_slot_title(state, index)
    {
        return Some(format!(
            "{} #{} · {name}",
            state.t("convoy.col_slot"),
            index + 1
        ));
    }
    draft_unit_location(state, record_id)
}

/// Roster label for the record that owns a draft, so same-field drafts stay distinguishable.
fn draft_unit_location(state: &AppState, record_id: Option<OpaqueRecordId>) -> Option<String> {
    let record_id = record_id?;
    let save = state.save_file.as_ref()?;
    for index in 0..save.unit_count() {
        if state.unit_record_id(index) == Some(record_id) {
            let unit = save.unit_at(index).ok()?;
            let name = state.unit_name(unit.person_id, Some(index));
            return Some(format!("#{:02} {name}", index + 1));
        }
    }
    None
}

pub fn pending_changes_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    _active_view: Signal<ActiveView>,
    drafts_revision: Signal<u64>,
    file_revision: Signal<u64>,
) -> impl IntoElement {
    let changes_revision = signal(0usize);
    let (
        title,
        no_workspace,
        discard_all,
        save_all,
        empty_title,
        empty_desc,
        summary_fields,
        summary_files,
        summary_drafts,
        baseline_label,
        modified_label,
        discard_field,
        modified_fields,
        discard_file,
        unsettled_title,
        unsettled_desc,
        draft_badge,
        draft_invalid_badge,
        discard_draft,
        draft_discarded,
        other_drafts_notice,
        discard_nothing_active,
    ) = state.with(|s| {
        (
            s.t("pending.title"),
            s.t("pending.no_workspace"),
            s.t("pending.discard_all"),
            s.t("pending.save_all"),
            s.t("pending.empty_title"),
            s.t("pending.empty_desc"),
            s.t("pending.summary_fields"),
            s.t("pending.summary_files"),
            s.t("pending.summary_drafts"),
            s.t("pending.baseline"),
            s.t("pending.modified"),
            s.t("pending.discard_field"),
            s.t("pending.modified_fields"),
            s.t("pending.discard_file"),
            s.t("pending.unsettled_title"),
            s.t("pending.unsettled_desc"),
            s.t("pending.draft_badge"),
            s.t("pending.draft_invalid_badge"),
            s.t("pending.discard_draft"),
            s.t("pending.draft_discarded"),
            s.t("pending.other_drafts_notice"),
            s.t("pending.discard_nothing_active"),
        )
    });
    view()
        .flex_col()
        .gap(px(16.0))
        // Header & Actions
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            text(title)
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                let _ = changes_revision.get();
                                let _ = is_dirty.get();
                                let _ = drafts_revision.get();
                                let _ = file_revision.get();
                                state.with(|s| {
                                    if let Some(sess) = &s.session {
                                        let changes = sess.compute_pending_changes();
                                        format!(
                                            "{summary_fields}: {} · {summary_files}: {} · \
                                             {summary_drafts}: {}",
                                            changes.len(),
                                            changes.affected_file_count(),
                                            s.drafts.len_for(s.current_file_id)
                                        )
                                    } else {
                                        no_workspace.clone()
                                    }
                                })
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(dynamic(move || {
                    let _ = changes_revision.get();
                    let _ = drafts_revision.get();
                    let _ = file_revision.get();
                    let (workspace_has_pending, current_has_pending) = state.with(|s| {
                        let changes = s
                            .session
                            .as_ref()
                            .is_some_and(|session| !session.compute_pending_changes().is_empty());
                        let drafts = !s.drafts.drafts.is_empty();
                        let current_drafts = s.drafts.len_for(s.current_file_id) > 0;
                        (changes || drafts, changes || current_drafts)
                    });
                    if !workspace_has_pending {
                        // Nothing to save or discard: the actions stay absent instead of
                        // offering an enabled destructive action for an empty state.
                        return view().flex_row();
                    }
                    let discard_nothing_active = discard_nothing_active.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        // Discard All
                        .child(ui_button(
                            discard_all.clone(),
                            ButtonVariant::DangerGhost,
                            ButtonSize::Sm,
                            move || {
                                let (message, dirty) = state.with(|s| {
                                    let active_changes = s
                                        .session
                                        .as_ref()
                                        .map(|session| session.compute_pending_changes().len())
                                        .unwrap_or(0);
                                    let active_drafts = s.drafts.len_for(s.current_file_id);
                                    s.discard_scope(DiscardScope::Workspace);
                                    let message = if active_changes == 0
                                        && active_drafts == 0
                                        && !s.drafts.is_empty()
                                    {
                                        (discard_nothing_active.clone(), false)
                                    } else {
                                        s.status_message.clone().unwrap_or_default()
                                    };
                                    (message, s.is_dirty())
                                });
                                status_text.set(Some(message));
                                is_dirty.set(dirty);
                                changes_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                                drafts_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                            },
                        ))
                        // Save All
                        .child(when(move || current_has_pending, {
                            let save_all = save_all.clone();
                            move || {
                                ui_button(
                                    save_all.clone(),
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    move || {
                                        let (message, dirty) = state.with(|s| {
                                            s.save_all();
                                            (s.status_message.clone(), s.is_dirty())
                                        });
                                        status_text.set(message);
                                        is_dirty.set(dirty);
                                        changes_revision.update(|value| {
                                            *value = value.wrapping_add(1);
                                        });
                                        drafts_revision.update(|value| {
                                            *value = value.wrapping_add(1);
                                        });
                                    },
                                )
                            }
                        }))
                })),
        )
        // Grouped Pending Diffs
        .child(dynamic(move || {
            let _ = changes_revision.get();
            let _ = is_dirty.get();
            let _ = drafts_revision.get();
            let _ = file_revision.get();
            let (diffs, drafts, is_empty, other_drafts) = state.with(|s| {
                let c = s
                    .session
                    .as_ref()
                    .map(|session| session.compute_pending_changes())
                    .unwrap_or_default();
                let drafts: Vec<(String, String, String, bool, Option<String>)> = s
                    .drafts
                    .drafts
                    .iter()
                    .filter(|(_, draft)| {
                        draft.file_id.is_none() || draft.file_id == s.current_file_id
                    })
                    .map(|(key, draft)| {
                        (
                            key.clone(),
                            draft_field_label(s, draft.field_id.as_str()),
                            draft.raw_text.clone(),
                            draft.validation_error.is_some(),
                            draft_location(s, draft.field_id.as_str(), draft.unit_record),
                        )
                    })
                    .collect();
                let visible_drafts = s.drafts.len_for(s.current_file_id);
                let other_drafts = s.drafts.drafts.len().saturating_sub(visible_drafts);
                let empty = c.diffs.is_empty() && drafts.is_empty();
                (c.diffs, drafts, empty, other_drafts)
            });

            if is_empty {
                // The card description already states that the file matches its baseline;
                // the body only adds what the description cannot say.
                let mut body = view().flex_col().gap(px(8.0)).p(px(8.0));
                if other_drafts > 0 {
                    body = body.child(
                        text(other_drafts_notice.replace("{count}", &other_drafts.to_string()))
                            .text_sm()
                            .text_color(colors::STATUS_WARNING),
                    );
                }
                return card_panel(empty_title.clone(), Some(empty_desc.clone()), body)
                    .into_element();
            }

            // Group diffs by file_id
            use std::collections::BTreeMap;
            let mut grouped: BTreeMap<u64, (String, Vec<PendingDiff>)> = BTreeMap::new();
            for d in diffs {
                let fid_raw = d.file_id.0;
                let path_display = d.path_key.display_path();
                grouped
                    .entry(fid_raw)
                    .or_insert_with(|| (path_display, Vec::new()))
                    .1
                    .push(d);
            }

            let mut col = view().flex_col().gap(px(12.0));

            if other_drafts > 0 {
                col = col.child(
                    view()
                        .p(px(10.0))
                        .rounded_md()
                        .bg(colors::BG_CARD_SUBTLE)
                        .border(px(1.0))
                        .border_color(colors::STATUS_WARNING)
                        .child(
                            text(other_drafts_notice.replace("{count}", &other_drafts.to_string()))
                                .text_sm()
                                .text_color(colors::STATUS_WARNING),
                        ),
                );
            }

            // Drafts are not domain diffs yet, but they block save and are visible here so
            // they can be resolved or explicitly discarded in the same place.
            if !drafts.is_empty() {
                let mut rows = view().flex_col().gap(px(6.0));
                for (key, label, draft_text, invalid, location) in drafts {
                    let key_for_discard = key.clone();
                    let badge_text = if invalid {
                        draft_invalid_badge.clone()
                    } else {
                        draft_badge.clone()
                    };
                    let discard_message = draft_discarded.clone();
                    rows = rows.child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .p(px(8.0))
                            .rounded_md()
                            .bg(colors::BG_CARD_SUBTLE)
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(ui_badge(
                                        badge_text,
                                        if invalid {
                                            BadgeVariant::Warning
                                        } else {
                                            BadgeVariant::Default
                                        },
                                    ))
                                    .child(
                                        text(match location {
                                            Some(location) => format!("{location} · {label}"),
                                            None => label,
                                        })
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_PRIMARY),
                                    )
                                    .child(
                                        text(draft_text)
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if invalid {
                                                colors::STATUS_WARNING
                                            } else {
                                                colors::TEXT_PRIMARY
                                            }),
                                    ),
                            )
                            .child(ui_button(
                                discard_draft.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    let (message, dirty) = state.with(|s| {
                                        s.drafts.remove(&key_for_discard);
                                        (discard_message.clone(), s.is_dirty())
                                    });
                                    status_text.set(Some((message, false)));
                                    is_dirty.set(dirty);
                                    changes_revision.update(|value| {
                                        *value = value.wrapping_add(1);
                                    });
                                    drafts_revision.update(|value| {
                                        *value = value.wrapping_add(1);
                                    });
                                },
                            )),
                    );
                }
                col = col.child(card_panel(
                    unsettled_title.clone(),
                    Some(unsettled_desc.clone()),
                    rows,
                ));
            }

            for (fid_raw, (path_str, file_diffs)) in grouped {
                let fid = FileId(fid_raw);
                let p_str = path_str.clone();
                let count = file_diffs.len();

                let mut rows = view().flex_col().gap(px(6.0));

                for d in file_diffs {
                    let field_id = d.field_id.clone();
                    let record_id = d.record_id;
                    let cat = d.category.clone();
                    let ent = d.entity_name.clone();
                    let fld = d.field_name.clone();
                    let base_val = d.baseline_display.clone();
                    let curr_val = d.current_display.clone();
                    let fid_for_discard = field_id.clone();

                    rows = rows.child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .p(px(8.0))
                            .rounded_md()
                            .bg(colors::BG_CARD_SUBTLE)
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(ui_badge(cat, BadgeVariant::Default))
                                    .child(
                                        text(format!("{ent} · {fld}"))
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    )
                                    .child(
                                        text(format!("{baseline_label}: {base_val}"))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(text("→").text_xs().text_color(colors::TEXT_MUTED))
                                    .child(
                                        text(format!("{modified_label}: {curr_val}"))
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(colors::STATUS_SUCCESS),
                                    ),
                            )
                            .child(ui_button(
                                discard_field.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    let f_id = fid_for_discard.clone();
                                    let (message, dirty) = state.with(|s| {
                                        s.discard_scope(DiscardScope::Field {
                                            file_id: fid,
                                            field_id: f_id,
                                            record_id,
                                        });
                                        (s.status_message.clone(), s.is_dirty())
                                    });
                                    status_text.set(message);
                                    is_dirty.set(dirty);
                                    changes_revision.update(|value| {
                                        *value = value.wrapping_add(1);
                                    });
                                    drafts_revision.update(|value| {
                                        *value = value.wrapping_add(1);
                                    });
                                },
                            )),
                    );
                }

                let file_card = card_panel(
                    format!("📁 {}", path_str),
                    Some(format!("{count} {modified_fields}")),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .child(view().flex_row().justify_end().child(ui_button(
                            format!("{discard_file} {p_str}"),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                let (message, dirty) = state.with(|s| {
                                    s.discard_scope(DiscardScope::Document { file_id: fid });
                                    (s.status_message.clone(), s.is_dirty())
                                });
                                status_text.set(message);
                                is_dirty.set(dirty);
                                changes_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                                drafts_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                            },
                        )))
                        .child(rows),
                );

                col = col.child(file_card);
            }

            col.into_element()
        }))
}
