//! Cross-platform headless version-history workflows against the real history catalog.
//!
//! The pane lists committed versions from the open workspace's `HistoryStore` and drives
//! compare, restore, export and delete from that live catalog, so these scenarios assert the
//! observable behavior instead of a placeholder port reason.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless};

fn save_level(
    headless: &mut nsh_testing::Headless,
    level: &str,
    version: u32,
) -> Result<(), String> {
    headless.clear("label:Level")?;
    headless.type_text("label:Level", level)?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;
    headless.press("role:button[Save All]")?;
    headless.wait_for(&format!("text:/version #{version}/"))?;
    Ok(())
}

fn open_history_with_versions() -> Result<(IsolatedApp, nsh_testing::Headless), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    save_level(&mut headless, "17", 2)?;
    save_level(&mut headless, "18", 3)?;
    save_level(&mut headless, "19", 4)?;
    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;
    Ok((app, headless))
}

/// Selects a version row by its stable accessible label.
fn select_version(headless: &mut nsh_testing::Headless, number: u32) -> Result<(), String> {
    let label = format!("role:button[/^Version #{number} · /]");
    headless.wait_for(&label)?;
    headless.press(&label)?;
    support::wait_selected(
        headless,
        &label,
        &format!("version #{number} must report the selected state"),
    )
}

#[test]
fn history_lists_committed_versions_with_their_provenance() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    // The catalog is the real repository listing: a baseline plus three saves, newest first.
    for number in [4, 3, 2, 1] {
        headless.wait_for(&format!("role:button[/Version #{number} · /]"))?;
    }
    headless.wait_for("text:/Initial baseline/")?;
    headless.wait_for("text:/Current protected/")?;
    headless.wait_for("text:/Version History Catalog/")?;
    Ok(())
}

#[test]
fn history_actions_enable_only_with_a_selected_version() -> Result<(), String> {
    let (app, mut headless) = open_history_with_versions()?;

    for label in ["Compare", "Restore", "Export…", "Delete…"] {
        assert!(
            !headless
                .screen()
                .enabled(&format!("role:button[{label}]"))?,
            "{label} must stay disabled until a version is selected"
        );
    }

    // The newest version is the current one, so delete stays protected after selection.
    select_version(&mut headless, 4)?;
    assert!(
        headless.screen().enabled("role:button[Compare]")?,
        "compare needs a selection and at least two committed versions"
    );
    assert!(
        headless.screen().enabled("role:button[Restore]")?,
        "restore is available for any selected committed version"
    );
    assert!(
        !headless.screen().enabled("role:button[Delete…]")?,
        "the current version must stay protected from deletion"
    );

    // An older intermediate save is deletable; the initial baseline never is.
    select_version(&mut headless, 2)?;
    assert!(
        headless.screen().enabled("role:button[Delete…]")?,
        "an intermediate committed version may be deleted"
    );
    select_version(&mut headless, 1)?;
    assert!(
        !headless.screen().enabled("role:button[Delete…]")?,
        "the initial baseline must stay protected from deletion"
    );
    assert!(
        !app.path().join("exports").exists(),
        "listing history must not create an output directory"
    );
    Ok(())
}

#[test]
fn history_delete_asks_for_confirmation_and_removes_only_that_version() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    select_version(&mut headless, 2)?;
    headless.answer_dialogs_myself();
    headless.press("role:button[Delete…]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Confirm delete")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press("Cancel".to_owned()))?;
    assert!(headless.pending_dialog().is_none());
    headless.wait_for("role:button[/Version #2 · /]")?;

    headless.press("role:button[Delete…]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Confirm delete")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press("Delete…".to_owned()))?;
    headless.wait_for("text:/Version #2 deleted/")?;
    headless.wait_for_gone(
        "role:button[/Version #2 · /]",
        std::time::Duration::from_secs(5),
    )?;
    headless.wait_for("role:button[/Version #3 · /]")?;
    Ok(())
}

#[test]
fn history_filter_and_sort_narrow_the_visible_catalog() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.type_text("Filter versions…", "2")?;
    headless.wait_for("role:button[/Version #2 · /]")?;
    assert!(
        !headless.screen().matches("role:button[/Version #3 · /]")?,
        "a numeric filter must hide versions whose number does not match"
    );
    headless.clear("Filter versions…")?;
    headless.wait_for("role:button[/Version #4 · /]")?;

    // The sort action is a real toggle over the live catalog.
    assert!(
        headless
            .screen()
            .enabled("role:button[/Sort: Newest First/]")?,
        "the sort action must be operable against the real catalog"
    );
    headless.press("role:button[/Sort: Newest First/]")?;
    headless.wait_for("role:button[/Sort: Oldest First/]")?;
    let first = headless
        .screen()
        .layout_nodes()
        .iter()
        .filter_map(|node| {
            let label = node.text.as_ref()?.text.visible_text().trim().to_owned();
            let number = label.strip_prefix('#')?.parse::<u32>().ok()?;
            Some((node.bounds.origin.y.0, number))
        })
        .collect::<Vec<_>>();
    let mut ordered = first.clone();
    ordered.sort_by(|left, right| {
        left.0
            .partial_cmp(&right.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    assert_eq!(
        ordered.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
        vec![1, 2, 3, 4],
        "sorting oldest first must list version #1 above version #4: {first:?}"
    );
    Ok(())
}

#[test]
fn history_filter_survives_a_tab_switch() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.type_text("Filter versions…", "3")?;
    assert_eq!(
        headless.screen().input_text("Filter versions…")?,
        Some("3"),
        "the filter input retains typed state"
    );

    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;

    assert_eq!(
        headless.screen().input_text("Filter versions…")?,
        Some("3"),
        "the history filter must survive a tab switch instead of resetting the catalog"
    );
    headless.wait_for("role:button[/Version #3 · /]")?;
    Ok(())
}

#[test]
fn restore_is_blocked_while_another_file_holds_a_draft() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for("role:combobox[Choose save slot] >> text:Auto")?;

    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;
    select_version(&mut headless, 2)?;
    headless.press("role:button[Restore]")?;

    // A draft in an inactive file blocks the whole-folder restore and points at Changes.
    headless.wait_for("Restore Blocked by Unsettled Work")?;
    headless.wait_for("text:/Resolve or discard pending changes/")?;
    headless.press("role:button[Go to Pending Changes]")?;
    headless.wait_for("Pending Changes")?;
    Ok(())
}
